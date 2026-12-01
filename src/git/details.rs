use super::{Repository, output, text};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Days, NaiveDate, Utc};
use gpui_kit::component::diff::DiffFile;
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

const ACTIVITY_DAYS: u64 = 365;

pub struct RepositoryDetails {
    pub remotes: BTreeMap<String, RemoteUrls>,
    pub activity: Vec<DayActivity>,
    pub languages: Vec<LanguageSize>,
}

#[derive(Default)]
pub struct RemoteUrls {
    pub fetch: Vec<String>,
    pub push: Vec<String>,
}

#[derive(Clone, Copy)]
pub struct DayActivity {
    pub date: NaiveDate,
    pub commits: u64,
}

pub struct LanguageSize {
    pub name: String,
    pub bytes: u64,
}

impl RepositoryDetails {
    pub fn load(root: &Path) -> Result<Self> {
        Self::load_on(root, Utc::now().date_naive())
    }

    fn load_on(root: &Path, today: NaiveDate) -> Result<Self> {
        let repo = Repository::open(root)?;
        ensure!(
            repo.root == root,
            "The saved path is no longer a repository root"
        );
        let remotes = remote_urls(&repo)?;
        let start = today - Days::new(ACTIVITY_DAYS - 1);
        let mut activity: Vec<_> = (0..ACTIVITY_DAYS)
            .map(|offset| DayActivity {
                date: start + Days::new(offset),
                commits: 0,
            })
            .collect();
        let mut languages = Vec::new();
        // Resolve HEAD once so both sections describe the same checked-out commit.
        let head = repo
            .command()
            .args(["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
            .output()?;
        if head.status.success() {
            let revision = text(head.stdout)?;
            let revision = revision.trim();
            let dates = output(
                repo.command()
                    .env("GIT_NO_LAZY_FETCH", "1")
                    .args(["log", "--format=%ct", "--no-show-signature"])
                    .arg(format!("--since-as-filter={start}T00:00:00Z"))
                    .arg(revision)
                    .arg("--"),
                false,
            )?;
            for line in text(dates)?.lines() {
                let timestamp = line.parse()?;
                let day = DateTime::from_timestamp(timestamp, 0)
                    .context("Invalid Git commit timestamp")?
                    .date_naive();
                if let Ok(offset) = usize::try_from((day - start).num_days())
                    && let Some(day) = activity.get_mut(offset)
                {
                    day.commits += 1;
                }
            }
            let tree = output(
                repo.command()
                    .env("GIT_NO_LAZY_FETCH", "1")
                    .args(["ls-tree", "-rlz", revision]),
                false,
            )?;
            languages = language_sizes(&tree)?;
        } else if head.status.code() != Some(1) {
            bail!("{}", String::from_utf8_lossy(&head.stderr).trim());
        }
        Ok(Self {
            remotes,
            activity,
            languages,
        })
    }
}

fn remote_urls(repo: &Repository) -> Result<BTreeMap<String, RemoteUrls>> {
    let config = output(
        repo.command().args([
            "config",
            "--null",
            "--get-regexp",
            r"^remote\..*\.(url|pushurl)$",
        ]),
        true,
    )?;
    let mut remotes = BTreeMap::<String, RemoteUrls>::new();
    for entry in config
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
    {
        let entry = String::from_utf8_lossy(entry);
        let (key, url) = entry.split_once('\n').context("Missing Git remote URL")?;
        let (name, field) = key["remote.".len()..]
            .rsplit_once('.')
            .context("Missing Git remote name")?;
        let remote = remotes.entry(name.into()).or_default();
        let urls = if field == "pushurl" {
            &mut remote.push
        } else {
            &mut remote.fetch
        };
        let url = url.lines().next().unwrap_or_default();
        // HTTP(S) usernames can themselves be access tokens.
        if let Some((scheme, address)) = url.split_once("://")
            && (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
            && let Some(at) = address
                .split(['/', '?', '#'])
                .next()
                .and_then(|authority| authority.rfind('@'))
        {
            urls.push(format!("{scheme}://{}", &address[at + 1..]));
        } else {
            urls.push(url.into());
        }
    }
    Ok(remotes)
}

fn language_sizes(tree: &[u8]) -> Result<Vec<LanguageSize>> {
    let mut sizes = HashMap::new();
    for entry in tree
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
    {
        let mut parts = entry.splitn(2, |byte| *byte == b'\t');
        let metadata = parts.next().unwrap_or_default();
        let file = parts.next().context("Missing Git tree path")?;
        let mut fields = std::str::from_utf8(metadata)?.split_ascii_whitespace();
        if !matches!(fields.next(), Some("100644" | "100755")) {
            continue;
        }
        let size = fields.nth(2).context("Missing Git blob size")?;
        // A partial clone may not have the blob locally.
        let Ok(bytes) = size.parse::<u64>() else {
            continue;
        };
        if bytes > 0
            && let Some(language) = source_language(&String::from_utf8_lossy(file))
        {
            *sizes.entry(language).or_default() += bytes;
        }
    }
    let mut languages: Vec<_> = sizes
        .into_iter()
        .map(|(name, bytes)| LanguageSize { name, bytes })
        .collect();
    languages.sort_unstable_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    Ok(languages)
}

fn source_language(file: &str) -> Option<String> {
    let language = DiffFile::unchanged(file.to_owned(), "").language();
    Some(match language.as_ref() {
        "text" | "diff" | "markdown" | "json" | "toml" | "yaml" => return None,
        "bash" => "Shell".into(),
        "csharp" => "C#".into(),
        "cpp" => "C++".into(),
        "javascript" => "JavaScript".into(),
        "typescript" | "tsx" => "TypeScript".into(),
        "cmake" => "CMake".into(),
        "graphql" => "GraphQL".into(),
        "php" | "sql" | "html" | "css" | "ejs" | "erb" => language.to_ascii_uppercase(),
        name => name.get(..1)?.to_ascii_uppercase() + name.get(1..)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{
        command,
        tests::{fixture, run},
    };
    use std::fs;

    #[test]
    fn details_use_committed_source_sizes_and_daily_commit_dates() {
        let (_directory, repo) = fixture();
        run(
            &repo.root,
            &[
                "remote",
                "add",
                "team.origin",
                "https://token@example.test/project",
            ],
        );
        run(
            &repo.root,
            &[
                "remote",
                "set-url",
                "--push",
                "team.origin",
                "git@example.test:project",
            ],
        );
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let empty = RepositoryDetails::load_on(&repo.root, today).unwrap();
        let remote = &empty.remotes["team.origin"];
        assert_eq!(remote.fetch, ["https://example.test/project"]);
        assert_eq!(remote.push, ["git@example.test:project"]);
        assert!(empty.languages.is_empty());
        assert_eq!(empty.activity.len(), 365);
        assert!(empty.activity.iter().all(|day| day.commits == 0));

        fs::write(repo.root.join("source.rs"), "ab\n").unwrap();
        fs::write(repo.root.join("page.tsx"), "abcd\n").unwrap();
        fs::write(
            repo.root.join("README.md"),
            "documentation that does not count",
        )
        .unwrap();
        run(&repo.root, &["add", "--all"]);
        let oldest = empty.activity[0].date;
        assert_eq!(oldest, today - Days::new(364));
        for date in [
            oldest,
            oldest - Days::new(1),
            today,
            today - Days::new(1),
            today,
            today + Days::new(1),
        ] {
            output(
                command(&repo.root)
                    .env("GIT_COMMITTER_DATE", &format!("{date}T00:00:00Z"))
                    .args(["commit", "--allow-empty", "-m", "fixture"]),
                false,
            )
            .unwrap();
        }
        fs::write(repo.root.join("source.rs"), "longer working copy").unwrap();
        fs::write(repo.root.join("untracked.py"), "untracked").unwrap();

        let details = RepositoryDetails::load_on(&repo.root, today).unwrap();
        assert_eq!(details.activity[0].commits, 1);
        assert_eq!(details.activity[363].commits, 1);
        assert_eq!(details.activity[364].date, today);
        assert_eq!(details.activity[364].commits, 2);
        assert_eq!(
            details.activity.iter().map(|day| day.commits).sum::<u64>(),
            4
        );
        assert_eq!(
            details
                .languages
                .iter()
                .map(|language| (language.name.as_str(), language.bytes))
                .collect::<Vec<_>>(),
            [("TypeScript", 5), ("Rust", 3)]
        );
    }
}
