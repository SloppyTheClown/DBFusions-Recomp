//! Updates from the releases of one of our programs on GitHub: which one is offered, its download, whether it is ours, and putting it in place.
//! No window in here: the game (updater.rs) and DBFusions-Studio (its updater.rs; its build.py takes this file from here) both use it.
//! Nothing is sent but the requests themselves. fix_zakuro.py puts this file into the port's copy of Zakuro

use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::update_signature;

/// in the name of the release's file for this system, and how that name ends
const SYSTEM: &str = if cfg!(windows) { "windows" } else { std::env::consts::OS };
const PACKAGE: &str = ".zip";
/// how long the check and the download may take, in seconds
const CHECK_TIME: u32 = 30;
const DOWNLOAD_TIME: u32 = 1800;
/// in Product::old while the files are being swapped: what was going to be, so that the next start can take a stopped update back
const UNFINISHED: &str = "unfinished.txt";
/// how much of a release's text is shown
const NOTES_LENGTH: usize = 1200;

/// which releases are offered
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// only full releases
    Public,
    /// the builds for testers too, GitHub's pre-releases made from the branch dev
    Dev,
}

impl Channel {
    /// for somebody who has not chosen: a tester's build goes on to the next one
    pub fn usual(version: &str) -> Channel {
        if dev_number(version).is_some() { Channel::Dev } else { Channel::Public }
    }
}

/// one of our programs
pub struct Product {
    /// in the text that is signed, so that a signature for one program is worth nothing for another
    pub name: &'static str,
    /// its releases, as GitHub's API lists them
    pub releases: &'static str,
    /// its file name in a release, without .exe
    pub program: &'static str,
    /// in the program's folder: the download being unpacked, what it replaced, deleted at the next start
    /// (a running program can be moved on Windows but not deleted), and the download itself
    pub new: &'static str,
    pub old: &'static str,
    pub download: &'static str,
    /// folders an update never writes to, whatever is in its file; lower case
    pub kept: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// older than the program: the way back from a tester's build to the last full release
    pub back: bool,
    url: String,
    /// what GitHub says the file's SHA256 is
    sha256: String,
    /// where our signature is
    signature: Option<String>,
}

/// curl or wget, for an address, to a file or to its output, giving up after so many seconds
pub type Fetch = fn(&str, Option<&Path>, u32) -> Result<Command, String>;

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    /// asked says the player pressed the button, who then wants to know when there's nothing new too
    Checking { asked: bool, found: Receiver<Result<Option<Release>, String>> },
    Available(Release),
    Downloading(Release, Receiver<Result<PathBuf, String>>),
    /// downloaded and checked
    Ready(Release, PathBuf),
}

/// what poll() found out
#[derive(Debug, PartialEq)]
pub enum News {
    Nothing,
    /// a release can be downloaded; asked as in State::Checking
    Found { asked: bool },
    /// the download came to its end, good or bad
    Downloaded,
}

/// the update of a program from the check to the finished download. What is slow runs on threads of its own
pub struct Updates {
    pub state: State,
    /// what came of the last thing asked for
    pub note: Option<String>,
    product: &'static Product,
    version: &'static str,
    fetch: Fetch,
    /// the one the state is about
    channel: Option<Channel>,
}

impl Updates {
    pub fn new(product: &'static Product, version: &'static str, fetch: Fetch) -> Updates {
        Updates { state: State::Idle, note: None, product, version: version.trim(), fetch, channel: None }
    }

    /// Asks GitHub, or `address` in tests. Nothing happens while something of this channel is on its way or waits
    pub fn check(&mut self, asked: bool, wanted: Channel, address: Option<String>) {
        if self.channel != Some(wanted) {
            match &self.state {
                // two downloads would write the same file
                State::Downloading(release, _) => {
                    self.note = Some(format!("Version {} is still being downloaded, look again after that.", release.version));
                    return;
                }
                State::Ready(_, file) => {
                    let _ = std::fs::remove_file(file);
                }
                _ => {}
            }
            self.state = State::Idle;
        }
        if !matches!(self.state, State::Idle) {
            return;
        }
        self.note = None;
        self.channel = Some(wanted);
        let (sender, found) = channel();
        let (version, fetch, address) = (self.version, self.fetch, address.unwrap_or_else(|| self.product.releases.to_owned()));
        std::thread::spawn(move || sender.send(find_release(fetch, &address, version, wanted)));
        self.state = State::Checking { asked, found };
    }

    /// file: where the download goes
    pub fn download(&mut self, file: Result<PathBuf, String>) {
        let State::Available(release) = &self.state else { return };
        let (release, (sender, done)) = (release.clone(), channel());
        let (wanted, product, fetch) = (release.clone(), self.product, self.fetch);
        std::thread::spawn(move || sender.send(file.and_then(|file| download(product, fetch, &wanted, file))));
        self.note = None;
        self.state = State::Downloading(release, done);
    }

    /// what the threads found
    pub fn poll(&mut self) -> News {
        match &self.state {
            State::Checking { asked, found } => {
                let (asked, result) = (*asked, match found.try_recv() {
                    Err(TryRecvError::Empty) => return News::Nothing,
                    Err(TryRecvError::Disconnected) => Err("The check stopped.".into()),
                    Ok(result) => result,
                });
                self.state = State::Idle;
                match result {
                    // the way back is for somebody who wants it, not a notice at each start
                    Ok(Some(release)) if asked || !release.back => {
                        log::info!("update: {} is available", release.version);
                        self.state = State::Available(release);
                        return News::Found { asked };
                    }
                    Ok(_) => self.note = Some("You have the newest version.".into()),
                    Err(error) => {
                        log::info!("update: not checked, {error}");
                        self.note = Some(format!("The check didn't work: {error}"));
                    }
                }
                News::Nothing
            }
            State::Downloading(release, done) => {
                let result = match done.try_recv() {
                    Err(TryRecvError::Empty) => return News::Nothing,
                    Err(TryRecvError::Disconnected) => Err("The download stopped.".into()),
                    Ok(result) => result,
                };
                match result {
                    Ok(file) => self.state = State::Ready(release.clone(), file),
                    Err(error) => {
                        log::warn!("update: {error}");
                        self.note = Some(error);
                        self.state = State::Available(release.clone());
                    }
                }
                News::Downloaded
            }
            _ => News::Nothing,
        }
    }

    /// Puts the downloaded release in place with `place`, the program has to be started again after it. false: nothing was changed
    pub fn install(&mut self, place: impl FnOnce(&Path) -> Result<(), String>) -> bool {
        let State::Ready(release, file) = &self.state else { return false };
        let result = place(file);
        let _ = std::fs::remove_file(file);
        match result {
            Ok(()) => {
                log::info!("update: {} is installed", release.version);
                true
            }
            Err(error) => {
                log::error!("update: not installed, {error}");
                self.note = Some(format!("The update couldn't be installed, nothing was changed: {error}"));
                self.state = State::Available(release.clone());
                false
            }
        }
    }
}

/// deletes what the last update replaced, at the start of the program. One that was stopped in the middle is taken back first
pub fn clean_up(product: &Product, root: &Path) {
    if let Err(error) = take_back(product, root) {
        log::error!("update: an unfinished one couldn't be taken back, tried again at the next start: {error}");
        return;
    }
    let _ = std::fs::remove_file(root.join(product.download));
    for name in [product.old, product.new] {
        let folder = root.join(name);
        if folder.is_dir() {
            if let Err(error) = std::fs::remove_dir_all(&folder) {
                log::debug!("{} stays till the next start, {error}", folder.display());
            }
        }
    }
}

/// the release to offer to somebody who has version `ours`
fn find_release(fetch: Fetch, address: &str, ours: &str, channel: Channel) -> Result<Option<Release>, String> {
    let output = fetch(address, None, CHECK_TIME)?.stdin(Stdio::null()).output().map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let releases: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| "GitHub's answer couldn't be read.")?;
    Ok(newest(&releases, ours, channel))
}

/// The newest release of the channel with a file for this system, when it is newer than ours. Somebody with a tester's build who wants
/// full releases gets the last one of those, also when it is older
fn newest(releases: &serde_json::Value, ours: &str, channel: Channel) -> Option<Release> {
    let of_channel = |release: &&serde_json::Value| {
        let for_testers = release["prerelease"] == true || release["tag_name"].as_str().is_some_and(|tag| dev_number(tag).is_some());
        release["draft"] != true && (channel == Channel::Dev || !for_testers)
    };
    let found = releases.as_array()?.iter().filter(of_channel).filter_map(|release| {
        let asset = release["assets"].as_array()?.iter().find(|asset| {
            let name = asset["name"].as_str().unwrap_or_default().to_ascii_lowercase();
            name.contains(SYSTEM) && name.ends_with(PACKAGE)
        })?;
        let version = release["tag_name"].as_str()?.trim_start_matches('v').to_owned();
        Some(Release {
            back: compare(&version, ours) == Ordering::Less,
            version,
            notes: release["body"].as_str().unwrap_or_default().chars().take(NOTES_LENGTH).collect(),
            signature: release["assets"].as_array()?.iter().find(|other| {
                other["name"].as_str().zip(asset["name"].as_str()).is_some_and(|(other, name)| other.strip_suffix(".sig") == Some(name))
            }).and_then(|other| other["browser_download_url"].as_str()).map(str::to_owned),
            url: asset["browser_download_url"].as_str()?.to_owned(),
            sha256: asset["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase(),
        })
    });
    let newest = found.max_by(|a, b| compare(&a.version, &b.version))?;
    match compare(&newest.version, ours) {
        Ordering::Greater => Some(newest),
        Ordering::Less if channel == Channel::Public && dev_number(ours).is_some() => Some(newest),
        _ => None,
    }
}

/// the N of 0.3.2-dev-N
fn dev_number(version: &str) -> Option<u64> {
    version.trim().split_once("-dev-")?.1.parse().ok()
}

/// Versions as semver orders them: 0.1.0-alpha.2 < 0.1.0-alpha.10 < 0.1.0-beta < 0.1.0. Two kinds are ours, made after the release they
/// are named after: a fourth number (a build to try, never published) and -dev-N (a release for testers), so
/// 0.1.0 < 0.1.0.1 < 0.1.0-dev-1 < 0.1.0-dev-10 < 0.1.1 (docs/releasing.md)
fn compare(one: &str, other: &str) -> Ordering {
    let parts = |version: &str| {
        let version = version.trim().trim_start_matches('v').split('+').next().unwrap_or_default().to_owned();
        let dev = dev_number(&version);
        let (numbers, stage) = version.split_once('-').map_or((version.as_str(), None), |(numbers, stage)| (numbers, Some(stage.to_owned())));
        let mut numbers: Vec<u64> = numbers.split('.').map(|number| number.parse().unwrap_or(0)).collect();
        numbers.resize(4, 0);
        numbers.insert(3, dev.map_or(0, |number| number.saturating_add(1)));
        (numbers, stage.filter(|_| dev.is_none()))
    };
    let ((numbers, stage), (other_numbers, other_stage)) = (parts(one), parts(other));
    numbers.cmp(&other_numbers).then_with(|| match (stage, other_stage) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(stage), Some(other)) => {
            let key = |stage: &str| -> Vec<(bool, u64, String)> {
                stage.split('.').map(|part| part.parse().map_or_else(|_| (true, 0, part.to_owned()), |number| (false, number, String::new()))).collect()
            };
            key(&stage).cmp(&key(&other))
        }
    })
}

/// downloads the release to file, compares its SHA256 with GitHub's and asks whether it is ours
fn download(product: &Product, fetch: Fetch, release: &Release, file: PathBuf) -> Result<PathBuf, String> {
    let output = fetch(&release.url, Some(&file), DOWNLOAD_TIME)?.stdin(Stdio::null()).output().map_err(|error| error.to_string())?;
    let result = match output.status.success() {
        false => Err(format!("The download didn't work: {}", String::from_utf8_lossy(&output.stderr).trim())),
        true => sha256(&file).map_err(|error| error.to_string()).and_then(|found| match found == release.sha256 {
            true => signed(product, fetch, release),
            false => Err("The download is damaged, try it again.".into()),
        }),
    };
    if result.is_err() {
        let _ = std::fs::remove_file(&file);
    }
    result.map(|()| file)
}

/// the SHA256 only says that it is the file on GitHub, the signature that it was us who put it there
fn signed(product: &Product, fetch: Fetch, release: &Release) -> Result<(), String> {
    if !update_signature::has_keys() {
        log::warn!("update: this program was built without a key to check updates with");
        return Ok(());
    }
    let Some(address) = &release.signature else { return Err("This update isn't signed by us, so it isn't installed.".into()) };
    let output = fetch(address, None, CHECK_TIME)?.stdin(Stdio::null()).output().map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!("The update's signature couldn't be downloaded: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    match update_signature::is_ours(product.name, &release.version, &release.sha256, &String::from_utf8_lossy(&output.stdout)) {
        true => Ok(()),
        false => Err("This update isn't signed by us, so it isn't installed.".into()),
    }
}

fn sha256(file: &Path) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut std::fs::File::open(file)?, &mut hasher)?;
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// the program's file name in a release
pub fn program(product: &Product) -> String {
    format!("{}{}", product.program, std::env::consts::EXE_SUFFIX)
}

/// Unpacks the release beside the one in root, then swaps the files. On an error the old ones are put back.
/// wanted: which of its files are taken, by their names in the release
pub fn install(product: &Product, file: &Path, root: &Path, wanted: impl Fn(&Path) -> bool) -> Result<(), String> {
    let (new, old) = (root.join(product.new), root.join(product.old));
    let text = |error: std::io::Error| error.to_string();
    for folder in [&new, &old] {
        if folder.exists() {
            std::fs::remove_dir_all(folder).map_err(text)?;
        }
    }
    let mut files = unpack(product, file, &new)?;
    files.retain(|name| wanted(name));
    // the program last: until then the old one starts, and takes back what was done
    files.sort_by_key(|name| *name == Path::new(&program(product)));
    let plan: String = files.iter().map(|name| format!("{}\t{}\n", if root.join(name).exists() { "old" } else { "new" }, name.display())).collect();
    std::fs::create_dir_all(&old).and_then(|()| std::fs::write(old.join(UNFINISHED), plan)).map_err(text)?;
    let mut done: Vec<(PathBuf, bool)> = Vec::new();
    let swapped = files.iter().try_for_each(|name| {
        let (target, kept) = (root.join(name), old.join(name));
        let replaces = target.exists();
        for folder in [target.parent(), kept.parent()].into_iter().flatten() {
            std::fs::create_dir_all(folder)?;
        }
        if replaces {
            std::fs::rename(&target, &kept)?;
        }
        done.push((name.clone(), replaces));
        std::fs::rename(new.join(name), &target)
    });
    if let Err(error) = swapped {
        for (name, replaced) in done.iter().rev() {
            let target = root.join(name);
            let _ = std::fs::remove_file(&target);
            if *replaced {
                if let Err(error) = std::fs::rename(old.join(name), &target) {
                    log::error!("update: {} is left in {}, {error}", name.display(), product.old);
                    return Err(error.to_string());      // the next start tries it again
                }
            }
        }
        let _ = std::fs::remove_file(old.join(UNFINISHED));
        return Err(error.to_string());
    }
    std::fs::remove_file(old.join(UNFINISHED)).map_err(text)?;
    let _ = std::fs::remove_dir_all(&new);
    Ok(())
}

/// puts the old files back when an update was stopped while it swapped them
fn take_back(product: &Product, root: &Path) -> std::io::Result<()> {
    let old = root.join(product.old);
    let Ok(plan) = std::fs::read_to_string(old.join(UNFINISHED)) else { return Ok(()) };
    // the program is the last: with the new one in place everything is
    if !old.join(program(product)).exists() {
        for (kind, name) in plan.lines().filter_map(|line| line.split_once('\t')) {
            let (target, kept) = (root.join(name), old.join(name));
            if kind == "old" && kept.exists() {
                if target.exists() {
                    std::fs::remove_file(&target)?;
                }
                std::fs::rename(&kept, &target)?;
            } else if kind == "new" && target.exists() {
                std::fs::remove_file(&target)?;
            }
        }
        log::warn!("update: the last one was stopped in the middle, the version before it is back");
    }
    std::fs::remove_file(old.join(UNFINISHED))
}

/// unpacks a release into a folder, gives its files' names in the release's folder. The zip may have it all in one folder
fn unpack(product: &Product, file: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(file).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    let program = program(product);
    let names: Vec<PathBuf> = archive.file_names().flatten().map(|name| PathBuf::from(name.as_ref())).collect();
    let top = names
        .iter()
        .filter(|name| name.file_name().is_some_and(|name| name == program.as_str()))
        .min_by_key(|name| name.components().count())
        .and_then(|name| name.parent())
        .ok_or("it isn't a release of this program")?
        .to_owned();
    let mut files = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        // enclosed_name is None for a name that would leave the folder
        let name = entry.enclosed_name().ok_or("it has a file outside its folder")?;
        let Ok(name) = name.strip_prefix(&top).map(Path::to_owned) else { continue };
        let first = name.components().next().map(|part| match part {
            Component::Normal(part) => part.to_string_lossy().to_ascii_lowercase(),
            _ => String::new(),
        });
        if entry.is_dir() || first.is_none_or(|first| product.kept.contains(&first.as_str()) || [product.new, product.old].iter().any(|ours| first.eq_ignore_ascii_case(ours))) {
            continue;
        }
        let target = folder.join(&name);
        std::fs::create_dir_all(target.parent().unwrap_or(folder)).map_err(|error| error.to_string())?;
        let mut output = std::fs::File::create(&target).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
        files.push(name);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const GAME: Product = Product {
        name: "Test",
        releases: "",
        program: "DragonBallFusions",
        new: "update.new",
        old: "update.old",
        download: "update.zip",
        kept: &["roms", "documents", "logs", "save_backups"],
    };
    const OLD: &str = GAME.old;

    #[test]
    fn versions_are_in_order() {
        let order = ["0.1.0-alpha.1", "v0.1.0-alpha.2", "0.1.0-alpha.10", "0.1.0-beta", "0.1.0", "0.1.0.1", "0.1.0.2", "0.1.0.10", "0.1.0-dev-1", "0.1.0-dev-2", "0.1.0-dev-10", "0.1.1-alpha", "0.2", "1.0.0"];
        for pair in order.windows(2) {
            assert_eq!(compare(pair[0], pair[1]), Ordering::Less, "{pair:?}");
        }
        assert_eq!(compare("v0.1.0", "0.1.0\n"), Ordering::Equal);
    }

    #[test]
    fn the_newest_release_with_a_file_for_this_system_is_found() {
        let release = |tag: &str, file: &str, draft: bool| {
            serde_json::json!({"tag_name": tag, "draft": draft, "body": "notes", "assets": [
                {"name": "source.txt", "browser_download_url": "x", "digest": "sha256:00"},
                {"name": file, "browser_download_url": format!("https://example.org/{tag}"), "digest": "sha256:AB"}]})
        };
        let ours = format!("game-{SYSTEM}{PACKAGE}");
        let list = serde_json::json!([
            release("v0.4.0", &ours, true),
            release("v0.3.0", &format!("game-other{PACKAGE}"), false),
            release("v0.1.0-alpha.2", &ours, false),
            release("v0.1.0-alpha.3", &ours, false),
        ]);
        let found = newest(&list, "0.1.0-alpha.1", Channel::Public).unwrap();
        assert_eq!((found.version.as_str(), found.sha256.as_str()), ("0.1.0-alpha.3", "ab"));
        assert_eq!(newest(&list, "0.1.0-alpha.3", Channel::Public), None);
        assert_eq!(newest(&serde_json::json!({"message": "Not Found"}), "0.1.0", Channel::Dev), None);
    }

    /// testers get dev builds and full releases, players only full ones, and a tester can go back to those
    #[test]
    fn the_channel_decides_what_is_offered() {
        let release = |tag: &str, before: bool| {
            serde_json::json!({"tag_name": tag, "draft": false, "prerelease": before, "assets": [
                {"name": format!("game-{SYSTEM}{PACKAGE}"), "browser_download_url": "x", "digest": "sha256:ab"}]})
        };
        let mut list = vec![release("v0.3.2-dev-9", true), release("v0.3.2-dev-10", true), release("v0.3.2", false), release("v0.3.1", false)];
        let offered = |list: &[serde_json::Value], ours: &str, channel: Channel| {
            newest(&serde_json::Value::from(list.to_vec()), ours, channel).map(|release| (release.version, release.back))
        };
        let is = |version: &str, back: bool| Some((version.to_owned(), back));
        assert_eq!(offered(&list, "0.3.1", Channel::Public), is("0.3.2", false));
        assert_eq!(offered(&list, "0.3.2", Channel::Public), None);
        assert_eq!(offered(&list, "0.3.2", Channel::Dev), is("0.3.2-dev-10", false));
        assert_eq!(offered(&list, "0.3.2.5", Channel::Dev), is("0.3.2-dev-10", false));
        assert_eq!(offered(&list, "0.3.2.5", Channel::Public), None);
        assert_eq!(offered(&list, "0.3.2-dev-10", Channel::Dev), None);
        assert_eq!(offered(&list, "0.3.2-dev-10", Channel::Public), is("0.3.2", true));
        // one that somebody forgot to mark as a pre-release on GitHub
        list.push(release("v0.3.2-dev-11", false));
        assert_eq!(offered(&list, "0.3.2", Channel::Public), None);
        list.push(release("v0.3.3", false));
        assert_eq!(offered(&list, "0.3.2-dev-11", Channel::Dev), is("0.3.3", false));
        assert_eq!(offered(&list, "0.3.2-dev-11", Channel::Public), is("0.3.3", false));
        let usual = ["0.3.2", "0.3.2.5", "0.3.2-alpha", "0.3.2-dev-1\n"].map(Channel::usual);
        assert_eq!(usual, [Channel::Public, Channel::Public, Channel::Public, Channel::Dev]);
    }

    #[test]
    fn a_release_knows_its_signature() {
        let asset = |name: &str| serde_json::json!({"name": name, "browser_download_url": format!("x/{name}"), "digest": "sha256:ab"});
        let zip = format!("game-{SYSTEM}{PACKAGE}");
        let list = |assets: Vec<serde_json::Value>| serde_json::json!([{"tag_name": "v2.0.0", "assets": assets}]);
        assert_eq!(newest(&list(vec![asset(&format!("{zip}.sig")), asset(&zip)]), "1.0.0", Channel::Public).unwrap().signature, Some(format!("x/{zip}.sig")));
        assert_eq!(newest(&list(vec![asset(&zip), asset("other.zip.sig")]), "1.0.0", Channel::Public).unwrap().signature, None);
    }

    /// stopped after each number of steps: every file is the old one again, or all are new
    #[test]
    fn a_stopped_update_is_taken_back() {
        let root = std::env::temp_dir().join(format!("dbf_updater_stopped_{}", std::process::id()));
        let program = program(&GAME);
        let files = ["a.txt", "tools/b.txt", program.as_str()];
        for stop in 0..=files.len() * 2 {
            let _ = std::fs::remove_dir_all(&root);
            let old = root.join(OLD);
            std::fs::create_dir_all(old.join("tools")).unwrap();
            std::fs::create_dir_all(root.join("tools")).unwrap();
            // b.txt is new in the update
            for name in ["a.txt", &program] {
                std::fs::write(root.join(name), "old").unwrap();
            }
            std::fs::write(old.join(UNFINISHED), format!("old\ta.txt\nnew\ttools/b.txt\nold\t{program}\n")).unwrap();
            for step in 0..stop {
                let name = files[step / 2];
                if step % 2 == 1 {
                    std::fs::write(root.join(name), "new").unwrap();
                } else if root.join(name).exists() {
                    std::fs::rename(root.join(name), old.join(name)).unwrap();
                }
            }
            if stop == files.len() * 2 - 1 {
                continue; // no program there to start: a moment between two renames
            }
            take_back(&GAME, &root).unwrap();
            let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();
            let (all, b) = if stop == files.len() * 2 { ("new", Some("new")) } else { ("old", None) };
            assert_eq!((read("a.txt").as_deref(), read("tools/b.txt").as_deref(), read(&program).as_deref()), (Some(all), b, Some(all)), "after {stop} steps");
            assert!(!old.join(UNFINISHED).exists());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    fn release_zip(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn an_update_replaces_the_program_and_nothing_of_the_players() {
        let root = std::env::temp_dir().join(format!("dbf_updater_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("roms")).unwrap();
        std::fs::create_dir_all(root.join("documents")).unwrap();
        let program = program(&GAME);
        for (name, text) in [(program.as_str(), "old"), ("roms/game.3ds", "mine"), ("documents/settings.toml", "mine")] {
            std::fs::write(root.join(name), text).unwrap();
        }
        let zip = root.join("update.zip");
        let inside = format!("DragonBallFusions/{program}");
        release_zip(
            &zip,
            &[(&inside, "new"), ("DragonBallFusions/tools/new.txt", "new"), ("DragonBallFusions/roms/game.3ds", "theirs"), ("DragonBallFusions/Documents/settings.toml", "theirs")],
        );
        install(&GAME, &zip, &root, |_| true).unwrap();
        let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!((read(&program), read("tools/new.txt")), ("new".into(), "new".into()));
        assert_eq!((read("roms/game.3ds"), read("documents/settings.toml")), ("mine".into(), "mine".into()));
        assert_eq!(read(&format!("{OLD}/{program}")), "old");

        // only what is wanted of it
        release_zip(&zip, &[(&program, "newer"), ("tools/new.txt", "newer")]);
        install(&GAME, &zip, &root, |name| name == Path::new(&program)).unwrap();
        assert_eq!((read(&program), read("tools/new.txt")), ("newer".into(), "new".into()));

        release_zip(&zip, &[("something.exe", "else")]);
        assert!(install(&GAME, &zip, &root, |_| true).is_err());
        release_zip(&zip, &[(&program, "bad"), ("../outside.txt", "bad")]);
        assert!(install(&GAME, &zip, &root, |_| true).is_err());
        assert_eq!(read(&program), "newer");
        std::fs::remove_dir_all(root).unwrap();
    }
}
