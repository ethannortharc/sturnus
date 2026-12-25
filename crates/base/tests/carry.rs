//! Files git ignores brought from a main checkout into a worktree just made of it (`carry`), on real repositories made
//! in a temporary folder. git reads nobody's settings here: the tests of this file run one at a time, with a home of
//! their own and no configuration of the machine's or the person's.

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, MutexGuard, Once};

use sturnus_base::carry::{self, Bounds, Failed, Left};

static ONE: Mutex<()> = Mutex::new(());
static ENV: Once = Once::new();

/// The file's lock, and git's world set once: a home of the tests' own, nobody's settings.
fn serial(root: &Path) -> MutexGuard<'static, ()> {
    let held = ONE.lock().unwrap_or_else(|e| e.into_inner());
    ENV.call_once(|| {
        let home = std::env::temp_dir().join(format!("sturnus-carry-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        // SAFETY: set once, under the file's lock, before any test of it runs a program.
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
            std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
            std::env::set_var("GIT_AUTHOR_NAME", "A Tester");
            std::env::set_var("GIT_AUTHOR_EMAIL", "tester@example.invalid");
            std::env::set_var("GIT_COMMITTER_NAME", "A Tester");
            std::env::set_var("GIT_COMMITTER_EMAIL", "tester@example.invalid");
        }
    });
    let _ = root;
    held
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// A repository at <tmp>/main with FILES tracked and committed on main, and a worktree of it at <tmp>/wt (made after
/// SETUP has put the untracked files in place).
struct Two {
    _tmp: tempfile::TempDir,
    root: std::path::PathBuf,
    main: std::path::PathBuf,
    wt: std::path::PathBuf,
    _held: MutexGuard<'static, ()>,
}

fn two(tracked: &[(&str, &str)], setup: impl FnOnce(&Path, &Path)) -> Two {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let held = serial(&root);
    let main = root.join("main");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    for (rel, text) in tracked {
        write(&main, rel, text);
        git(&main, &["add", "-f", rel]);
    }
    git(&main, &["commit", "-qm", "first", "--allow-empty"]);
    setup(&main, &root);
    let wt = root.join("wt");
    git(
        &main,
        &["worktree", "add", "-q", "-b", "wt", &s(&wt), "main"],
    );
    Two {
        _tmp: tmp,
        root,
        main,
        wt,
        _held: held,
    }
}

/// The files git ignores in the worktree, as git lists them, sorted.
fn ignored_in(wt: &Path) -> Vec<String> {
    let mut v: Vec<String> = git(
        wt,
        &[
            "status",
            "--porcelain",
            "--ignored",
            "--untracked-files=all",
        ],
    )
    .lines()
    .filter_map(|l| l.strip_prefix("!! "))
    .map(String::from)
    .collect();
    v.sort();
    v
}

const IGNORE: &str = "node_modules/\n.env*\nsecrets/\n*.log\nout/\nlinks/\nconf/local.json\n";

#[test]
fn what_is_brought_over_is_what_the_file_names_and_git_ignores() {
    let t = two(
        &[
            (".gitignore", IGNORE),
            ("keep.txt", "tracked\n"),
            ("tracked.env", "tracked and ignored\n"),
            ("conf/app.json", "{}\n"),
        ],
        |main, root| {
            write(
                main,
                ".worktreeinclude",
                "# what the worktree needs\n.env*\n!.env.example\nsecrets/\n**/*.log\nkeep.txt\ntracked.env\nuntracked.txt\nlinks/\nconf/local.json\n",
            );
            write(main, ".env", "KEY=made-up\n");
            std::fs::set_permissions(main.join(".env"), std::fs::Permissions::from_mode(0o600))
                .unwrap();
            write(main, ".env.example", "KEY=\n");
            write(main, "secrets/k", "made-up key\n");
            std::fs::set_permissions(main.join("secrets"), std::fs::Permissions::from_mode(0o700))
                .unwrap();
            write(main, "sub/deep/x.log", "a log\n");
            write(main, "top.log", "another\n");
            write(main, "untracked.txt", "not ignored\n");
            write(main, "out/o", "ignored, not named\n");
            write(main, "node_modules/a/b.js", "ignored, not named\n");
            write(main, "conf/local.json", "{\"local\": true}\n");
            std::fs::set_permissions(
                main.join("conf/local.json"),
                std::fs::Permissions::from_mode(0o640),
            )
            .unwrap();
            // (links: one to a file of the checkout, one to a file outside it, one to a folder outside it)
            write(root, "outside/secret.txt", "not to be read\n");
            std::fs::create_dir_all(main.join("links")).unwrap();
            symlink("../keep.txt", main.join("links/in")).unwrap();
            symlink(root.join("outside/secret.txt"), main.join("links/out")).unwrap();
            symlink(root.join("outside"), main.join("links/dir")).unwrap();
        },
    );
    let c = carry::carry(&s(&t.main), &s(&t.wt)).expect("a .worktreeinclude is there");
    assert_eq!(c.failed, None);
    assert_eq!(
        ignored_in(&t.wt),
        [
            ".env",
            "conf/local.json",
            "links/dir",
            "links/in",
            "links/out",
            "secrets/k",
            "sub/deep/x.log",
            "top.log"
        ]
    );
    assert_eq!((c.copied, c.left.clone(), c.more), (8, vec![], false));
    // (as they were, modes and all: a 0600 file stays 0600, a 0700 folder 0700)
    assert_eq!(
        std::fs::read_to_string(t.wt.join(".env")).unwrap(),
        "KEY=made-up\n"
    );
    let mode = |p: &str| {
        std::fs::symlink_metadata(t.wt.join(p))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(
        (mode(".env"), mode("conf/local.json"), mode("secrets")),
        (0o600, 0o640, 0o700)
    );
    assert_eq!(c.bytes, (12 + 16 + 12 + 6 + 8) as u64);
    // (links copied as links, saying what they said; nothing they lead to was read or copied)
    for (l, says) in [
        ("links/in", "../keep.txt".to_string()),
        ("links/out", s(&t.root.join("outside/secret.txt"))),
        ("links/dir", s(&t.root.join("outside"))),
    ] {
        let m = std::fs::symlink_metadata(t.wt.join(l)).unwrap();
        assert!(m.file_type().is_symlink(), "{l}");
        assert_eq!(s(&std::fs::read_link(t.wt.join(l)).unwrap()), says);
    }
    // (tracked, matched and ignored: the worktree's own, as git checked it out)
    assert_eq!(
        std::fs::read_to_string(t.wt.join("tracked.env")).unwrap(),
        "tracked and ignored\n"
    );
    assert_eq!(git(&t.wt, &["status", "--porcelain"]), "");
    assert_eq!(
        c.words(),
        (
            "从主工作区带过来 8 个 git 不管的文件（按 .worktreeinclude）".to_string(),
            "8 files git ignores brought over from the main checkout (as .worktreeinclude says)"
                .to_string()
        )
    );
}

#[test]
fn nothing_is_said_without_a_worktreeinclude() {
    let t = two(&[(".gitignore", IGNORE)], |main, _| {
        write(main, ".env", "KEY=1\n")
    });
    assert_eq!(carry::carry(&s(&t.main), &s(&t.wt)), None);
    assert_eq!(ignored_in(&t.wt), Vec::<String>::new());
    // (nor into the checkout itself, nor from a folder that is none)
    write(&t.main, ".worktreeinclude", ".env\n");
    assert_eq!(carry::carry(&s(&t.main), &s(&t.main)), None);
    assert_eq!(carry::carry(&s(&t.root.join("none")), &s(&t.wt)), None);
}

#[test]
fn a_worktreeinclude_that_cannot_be_read_is_said_and_nothing_is_brought() {
    let t = two(&[(".gitignore", IGNORE)], |main, root| {
        write(main, ".env", "KEY=1\n");
        write(root, "elsewhere", ".env\n");
    });
    let (main, wt) = (s(&t.main), s(&t.wt));
    let failed = |w: &str| {
        carry::carry(&main, &wt).map(|c| (c.failed.clone(), c.copied, c.words().1.contains(w)))
    };
    // (a link, even to a file that says the same: not followed)
    symlink(t.root.join("elsewhere"), t.main.join(".worktreeinclude")).unwrap();
    assert_eq!(
        failed("is no plain file"),
        Some((Some(Failed::NotFile), 0, true))
    );
    std::fs::remove_file(t.main.join(".worktreeinclude")).unwrap();
    // (a folder)
    std::fs::create_dir(t.main.join(".worktreeinclude")).unwrap();
    assert_eq!(
        failed("is no plain file"),
        Some((Some(Failed::NotFile), 0, true))
    );
    std::fs::remove_dir(t.main.join(".worktreeinclude")).unwrap();
    // (too large)
    write(&t.main, ".worktreeinclude", &"#\n".repeat(40_000));
    assert_eq!(
        failed("is over 64 KB"),
        Some((Some(Failed::TooLarge), 0, true))
    );
    // (not to be read by this user: a test run as root reads it all the same)
    write(&t.main, ".worktreeinclude", ".env\n");
    std::fs::set_permissions(
        t.main.join(".worktreeinclude"),
        std::fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    // SAFETY: geteuid only reads this process's user.
    if unsafe { libc::geteuid() } != 0 {
        let got = carry::carry(&main, &wt).unwrap();
        assert!(matches!(got.failed, Some(Failed::Unread(_))), "{got:?}");
        assert!(
            got.words().0.starts_with(".worktreeinclude 读不了："),
            "{:?}",
            got.words()
        );
    }
    assert_eq!(ignored_in(&t.wt), Vec::<String>::new());
}

#[test]
fn the_bounds_of_files_and_bytes_are_kept_and_what_was_left_out_is_said() {
    let t = two(&[(".gitignore", "*.dat\n")], |main, _| {
        write(main, ".worktreeinclude", "*.dat\n");
        for i in 0..10 {
            write(main, &format!("f{i}.dat"), &"x".repeat(100));
        }
    });
    let (main, wt) = (s(&t.main), s(&t.wt));
    let c = carry::carry_within(
        &main,
        &wt,
        Bounds {
            files: 4,
            bytes: 1 << 20,
            seconds: 30.0,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    assert_eq!((c.copied, c.bytes), (4, 400));
    assert_eq!(c.left, vec![(Left::Files, 6, "f4.dat".to_string())]);
    assert_eq!(ignored_in(&t.wt), ["f0.dat", "f1.dat", "f2.dat", "f3.dat"]);
    assert_eq!(
        c.words().0,
        "从主工作区带过来 4 个 git 不管的文件（按 .worktreeinclude）；留下了 6 个：超过 4 个文件的上限（比如 f4.dat）；装好的依赖这类大目录，交给准备命令去做更好"
    );
    // (the next one, into a worktree that has those four: they are left as they are, and the bytes run out)
    let c = carry::carry_within(
        &main,
        &wt,
        Bounds {
            files: 100,
            bytes: 250,
            seconds: 30.0,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    assert_eq!((c.copied, c.bytes), (2, 200));
    assert_eq!(
        c.left,
        vec![
            (Left::There, 4, "f0.dat".to_string()),
            (Left::Bytes, 4, "f6.dat".to_string())
        ]
    );
    assert_eq!(
        c.words().1,
        "2 files git ignores brought over from the main checkout (as .worktreeinclude says); 8 left out: 4 already in the new worktree, left as they are, 4 over the bound of 250 B (such as f0.dat)"
    );
    // (no time at all: git is not even asked)
    let c = carry::carry_within(
        &main,
        &wt,
        Bounds {
            files: 100,
            bytes: 1 << 20,
            seconds: 0.0,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    assert_eq!((c.failed.clone(), c.copied), (Some(Failed::Late(0.0)), 0));
    assert_eq!(
        c.words().1,
        "git did not list the files .worktreeinclude names within 0 seconds; no file git ignores was brought over"
    );
}

#[test]
fn a_file_already_in_the_worktree_is_left_as_it_is() {
    let t = two(&[(".gitignore", IGNORE)], |main, _| {
        write(main, ".worktreeinclude", ".env\nsecrets/\n");
        write(main, ".env", "FROM=main\n");
        write(main, "secrets/k", "from main\n");
    });
    write(&t.wt, ".env", "MINE=1\n");
    let c = carry::carry(&s(&t.main), &s(&t.wt)).unwrap();
    assert_eq!(
        std::fs::read_to_string(t.wt.join(".env")).unwrap(),
        "MINE=1\n"
    );
    assert_eq!(
        std::fs::read_to_string(t.wt.join("secrets/k")).unwrap(),
        "from main\n"
    );
    assert_eq!(
        (c.copied, c.left.clone()),
        (1, vec![(Left::There, 1, ".env".to_string())])
    );
    assert!(c.whole());
}

#[test]
fn nothing_is_written_outside_the_worktree_whatever_its_links_say() {
    let t = two(&[(".gitignore", IGNORE)], |main, root| {
        write(main, ".worktreeinclude", "secrets/\n.env\n");
        write(main, "secrets/k", "made-up key\n");
        write(main, ".env", "KEY=1\n");
        std::fs::create_dir_all(root.join("elsewhere")).unwrap();
    });
    // (a link where the checkout has a folder: the way ends there, and nothing reaches what it leads to)
    symlink(t.root.join("elsewhere"), t.wt.join("secrets")).unwrap();
    let c = carry::carry(&s(&t.main), &s(&t.wt)).unwrap();
    assert_eq!(
        std::fs::read_dir(t.root.join("elsewhere")).unwrap().count(),
        0
    );
    assert_eq!(
        (c.copied, c.left.clone()),
        (1, vec![(Left::Out, 1, "secrets/k".to_string())])
    );
    assert!(c.words().1.ends_with(
        "1 left out: behind a link that would lead out of the main checkout or the worktree (such as secrets/k)"
    ));
    assert_eq!(
        std::fs::read_to_string(t.wt.join(".env")).unwrap(),
        "KEY=1\n"
    );
}

#[test]
fn a_worktree_s_files_brought_from_a_session_s_own_worktree_come_from_the_main_checkout() {
    // (asked from inside another worktree: the main checkout is still the one read; `carry` is given it, as the deck
    // finds it with `repo_of`)
    let t = two(&[(".gitignore", IGNORE)], |main, _| {
        write(main, ".worktreeinclude", ".env\n");
        write(main, ".env", "KEY=main\n");
    });
    let second = t.root.join("wt2");
    git(
        &t.wt,
        &["worktree", "add", "-q", "-b", "wt2", &s(&second), "main"],
    );
    let common = git(
        &second,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let main = Path::new(common.trim()).parent().unwrap().to_path_buf();
    assert_eq!(main.canonicalize().unwrap(), t.main);
    let c = carry::carry(&s(&main), &s(&second)).unwrap();
    assert_eq!(c.copied, 1);
    assert_eq!(
        std::fs::read_to_string(second.join(".env")).unwrap(),
        "KEY=main\n"
    );
}

#[test]
fn a_pattern_that_names_everything_brings_only_files_never_another_worktree() {
    let t = two(&[(".gitignore", ".env\n.claude/\n")], |main, _| {
        write(main, ".worktreeinclude", "*\n");
        write(main, ".env", "KEY=1\n");
        write(main, "notes.txt", "untracked, not ignored\n");
    });
    // (a worktree of the repository inside its main checkout, as Sturnus keeps them: a repository of its own there)
    let inside = t.main.join(".claude/worktrees/other");
    git(
        &t.main,
        &["worktree", "add", "-q", "-b", "other", &s(&inside), "main"],
    );
    let c = carry::carry(&s(&t.main), &s(&t.wt)).unwrap();
    assert_eq!(ignored_in(&t.wt), [".env"]);
    assert_eq!(
        (c.copied, c.left.clone()),
        (
            1,
            vec![(Left::Odd, 1, ".claude/worktrees/other/".to_string())]
        )
    );
    assert!(!t.wt.join("notes.txt").exists());
}

// ---------- a large ignored tree, names git would read as more than names, and git failing partway ----------

/// Seventy thousand names git ignores in one folder (over 16 MB of them, more than is kept of its listing): the small
/// files at the top that this is for are brought over, as many of the rest as the bounds let in after them, and the
/// rest said in one plain line.
#[test]
fn a_large_ignored_tree_does_not_stop_the_small_files_at_the_top() {
    let long = "d".repeat(200);
    let t = two(&[(".gitignore", "big/\n.env\n")], |main, _| {
        write(main, ".worktreeinclude", "big/\n.env\n");
        write(main, ".env", "KEY=made-up\n");
        // (350 folders of 200 files, each name some 260 bytes long)
        for i in 0..350 {
            let d = main.join("big").join(format!("{long}{i:04}"));
            std::fs::create_dir_all(&d).unwrap();
            for k in 0..200 {
                std::fs::write(d.join(format!("file-name-of-some-length-{k:05}.js")), "").unwrap();
            }
        }
    });
    let c = carry::carry(&s(&t.main), &s(&t.wt)).unwrap();
    assert_eq!(
        std::fs::read_to_string(t.wt.join(".env")).unwrap(),
        "KEY=made-up\n"
    );
    assert_eq!((c.failed.clone(), c.copied, c.more), (None, 2000, true));
    let first = format!("big/{long}0009/file-name-of-some-length-00199.js");
    assert_eq!(c.left.len(), 1);
    assert_eq!((c.left[0].0, &c.left[0].2), (Left::Files, &first));
    assert!(c.left[0].1 > 50_000, "{:?}", c.left);
    let (zh, en) = c.words();
    assert_eq!(
        en,
        format!(
            "2000 files git ignores brought over from the main checkout (as .worktreeinclude says); more than {} left out: past the bound of 2000 files (such as {}…); a folder of dependencies is better made by the setup command",
            c.left[0].1,
            &first[..200]
        )
    );
    assert!(
        zh.ends_with("；装好的依赖这类大目录，交给准备命令去做更好"),
        "{zh}"
    );
    assert!(!zh.contains(['\0', '\n']) && !en.contains(['\0', '\n']));
}

/// Shallow first whatever the size of a tree before them (fixed in the second review): two hundred thousand files under
/// `node_modules/`, some 23 MB of names, more than is kept of one listing, and three small files of which two come
/// after that tree in git's order of the paths. Whether the tree is named as a folder (`node_modules/`, kept whole at
/// the top and opened after the files) or file by file (`*.js`, every name listed at the top: the shallowest kept),
/// the three are brought, and the whole is done well within the time. (Before, the names were read in the order of
/// the paths up to 16 MB, and `zz.local` and `web/.env.local` were never seen.)
#[test]
fn shallow_files_come_first_whatever_the_size_of_a_tree_before_them() {
    let long = "p".repeat(60);
    let ignore = "node_modules/\n.env\nzz.local\nweb/.env.local\n";
    let t = two(&[(".gitignore", ignore)], |main, _| {
        write(main, ".worktreeinclude", ignore);
        write(main, ".env", "KEY=1\n");
        write(main, "zz.local", "z\n");
        write(main, "web/.env.local", "w\n");
        for i in 0..2000 {
            let d = main.join("node_modules").join(format!("{long}{i:05}"));
            std::fs::create_dir_all(&d).unwrap();
            for k in 0..100 {
                std::fs::write(d.join(format!("a-module-file-of-a-package-{k:03}.js")), "")
                    .unwrap();
            }
        }
    });
    let listed = git(
        &t.main,
        &[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
        ],
    );
    assert!(listed.len() > 20 << 20, "{}", listed.len());
    let second = t.root.join("wt2");
    git(
        &t.main,
        &["worktree", "add", "-q", "-b", "wt2", &s(&second), "main"],
    );
    for (include, wt) in [
        (ignore.to_string(), &t.wt),
        (
            ".env\nzz.local\nweb/.env.local\n*.js\n".to_string(),
            &second,
        ),
    ] {
        write(&t.main, ".worktreeinclude", &include);
        let t0 = std::time::Instant::now();
        let c = carry::carry(&s(&t.main), &s(wt)).unwrap();
        let took = t0.elapsed().as_secs_f64();
        eprintln!(
            "{:?}: 200,000 files under node_modules/ in {took:.2} s: {}",
            include.lines().last().unwrap(),
            c.words().1
        );
        assert!(took < carry::SECONDS, "{took}");
        for f in [".env", "zz.local", "web/.env.local"] {
            assert!(wt.join(f).exists(), "{f} for {include:?}");
        }
        assert_eq!((c.copied, c.failed.clone(), c.more), (2000, None, true));
        assert_eq!(c.left[0].0, Left::Files);
    }
}

/// The paths git does not track in DIR, one by one as `status` lists them (ignored or not), sorted.
fn untracked_in(dir: &Path) -> Vec<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "status",
            "--porcelain",
            "-z",
            "--ignored",
            "--untracked-files=all",
        ])
        .output()
        .unwrap();
    let mut v: Vec<String> = out
        .stdout
        .split(|c| *c == 0)
        .filter(|e| e.starts_with(b"?? ") || e.starts_with(b"!! "))
        .map(|e| String::from_utf8_lossy(&e[3..]).into_owned())
        .collect();
    v.sort();
    v
}

/// What `ls-files -z ARGS` lists in DIR, sorted.
fn ls(dir: &Path, args: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = git(dir, &[&["ls-files", "-z"], args].concat())
        .split('\0')
        .filter(|n| !n.is_empty())
        .map(String::from)
        .collect();
    v.sort();
    v
}

/// The folders git keeps whole at the top (`--directory`), each then opened, bring what the plain listing names and
/// git ignores, and nothing else, asked one name a batch: a folder with a tracked file in it (never kept whole), an
/// empty one, ignore files of folders that take a file back (one inside a folder kept whole), a folder named only in
/// part, a folder all of whose files are named one by one, a file named beside one that is not (which
/// `--no-empty-directory` would leave out), a pattern taken back in `.worktreeinclude` itself, a repository of its own.
/// What is brought is held against git's own two listings.
#[test]
fn what_is_brought_folder_by_folder_is_what_the_plain_listing_names_and_git_ignores() {
    let ignore = "*.local\nnm/*\nemp/\npart/\ninner/\ncfg/*\nonly/\n";
    let t = two(
        &[
            (".gitignore", ignore),
            ("tr/tracked.txt", "t\n"),
            ("sub/.gitignore", "!keep.local\n"),
        ],
        |main, _| {
            write(
                main,
                ".worktreeinclude",
                "*.local\nnm/\nemp/\npart/sub/\ninner/\ncfg/*\n!cfg/keep.json\n",
            );
            for f in [
                "top.local",
                "sub/x.local",
                "sub/keep.local",
                "tr/x.local",
                "nm/a.js",
                "nm/keep.js",
                "nm/deep/b.js",
                "part/sub/f",
                "part/other/g",
                "cfg/a.json",
                "cfg/keep.json",
                "mix/a.local",
                "mix/b.txt",
                "only/a.local",
                "only/b.local",
            ] {
                write(main, f, &format!("{f}\n"));
            }
            write(main, "nm/.gitignore", "!keep.js\n");
            std::fs::create_dir_all(main.join("emp")).unwrap();
            let inner = main.join("inner");
            std::fs::create_dir_all(&inner).unwrap();
            git(&inner, &["init", "-q", "-b", "main"]);
            write(&inner, "in.local", "x\n");
        },
    );
    let c = carry::carry_within(
        &s(&t.main),
        &s(&t.wt),
        Bounds {
            batch: 1,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    // (what the patterns name, as git lists it file by file, and what git ignores: the files of both, and no folder)
    let named = ls(
        &t.main,
        &["--others", "--ignored", "--exclude-from=.worktreeinclude"],
    );
    let ignored = ls(&t.main, &["--others", "--ignored", "--exclude-standard"]);
    let both: Vec<String> = named
        .iter()
        .filter(|n| ignored.contains(n) && !n.ends_with('/'))
        .cloned()
        .collect();
    assert_eq!(untracked_in(&t.wt), both);
    assert_eq!(
        both,
        [
            "cfg/a.json",
            "mix/a.local",
            "nm/.gitignore",
            "nm/a.js",
            "nm/deep/b.js",
            "only/a.local",
            "only/b.local",
            "part/sub/f",
            "sub/x.local",
            "top.local",
            "tr/x.local"
        ]
        .map(String::from)
        .to_vec()
    );
    assert_eq!(
        (c.copied, c.left.clone(), c.more, c.failed.clone()),
        (
            both.len(),
            vec![(Left::Odd, 1, "inner/".to_string())],
            false,
            None
        )
    );
}

/// Shallow first: the files at the top, then one folder down, before a deep tree, whatever their names; what does not
/// fit is cut where the bound falls. A folder the patterns name whole is opened after the files, and once the bound is
/// reached it is not opened at all: it is said as a folder, with more in it than is counted.
#[test]
fn files_are_brought_in_the_order_of_their_depth_then_their_names() {
    let t = two(
        &[(
            ".gitignore",
            ".env\nzz.local\nconfig/local.json\nnode_modules/\n",
        )],
        |main, _| {
            write(
                main,
                ".worktreeinclude",
                ".env\nzz.local\nconfig/local.json\nnode_modules/\n",
            );
            write(main, ".env", "KEY=1\n");
            write(main, "zz.local", "local\n");
            write(main, "config/local.json", "{}\n");
            for i in 0..10 {
                write(main, &format!("node_modules/p/{i}.js"), "x\n");
            }
        },
    );
    let c = carry::carry_within(
        &s(&t.main),
        &s(&t.wt),
        Bounds {
            files: 3,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    assert_eq!(ignored_in(&t.wt), [".env", "config/local.json", "zz.local"]);
    assert_eq!(
        (c.copied, c.left.clone(), c.more),
        (3, vec![(Left::Files, 1, "node_modules/".to_string())], true)
    );
    assert_eq!(
        c.words(),
        (
            "从主工作区带过来 3 个 git 不管的文件（按 .worktreeinclude）；留下了 1 个以上：超过 3 个文件的上限（比如 node_modules/）；装好的依赖这类大目录，交给准备命令去做更好".to_string(),
            "3 files git ignores brought over from the main checkout (as .worktreeinclude says); more than 1 left out: past the bound of 3 files (such as node_modules/); a folder of dependencies is better made by the setup command".to_string()
        )
    );
    // (room for five: the folder is opened, and its files come shallow first until the bound falls among them)
    let second = t.root.join("wt2");
    git(
        &t.main,
        &["worktree", "add", "-q", "-b", "wt2", &s(&second), "main"],
    );
    let c = carry::carry_within(
        &s(&t.main),
        &s(&second),
        Bounds {
            files: 5,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    assert_eq!(
        ignored_in(&second),
        [
            ".env",
            "config/local.json",
            "node_modules/p/0.js",
            "node_modules/p/1.js",
            "zz.local"
        ]
    );
    assert_eq!(
        (c.copied, c.left.clone(), c.more),
        (
            5,
            vec![(Left::Files, 8, "node_modules/p/2.js".to_string())],
            false
        )
    );
}

/// A named FIFO in the place of the repository's own excludes file: each `check-ignore` waits on it until it is opened
/// for writing, and reads nothing. What `ls-files --exclude-from` does not read. Each opening lets one batch through.
struct Gate {
    fifo: std::path::PathBuf,
}

impl Gate {
    fn new(main: &Path, root: &Path) -> Gate {
        let fifo = root.join("excludes-fifo");
        Gate::make(&fifo);
        git(main, &["config", "core.excludesFile", &s(&fifo)]);
        Gate { fifo }
    }

    fn make(at: &Path) {
        let c = std::ffi::CString::new(s(at)).unwrap();
        // SAFETY: mkfifo with a NUL-ended path of the test's own folder.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    }

    /// The next git that waits on it let through: Ok once one did, Err when none came within ten seconds.
    fn open(&self) -> Result<(), ()> {
        use std::os::unix::fs::OpenOptionsExt;
        for _ in 0..2000 {
            match std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&self.fifo)
            {
                Ok(f) => {
                    // (another FIFO stands in its place before this git is let go: it may hold the old one open for a
                    // while yet, and what is opened next is to be the git after it)
                    let next = self.fifo.with_extension("next");
                    Gate::make(&next);
                    std::fs::rename(&next, &self.fifo).unwrap();
                    drop(f);
                    return Ok(());
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        }
        Err(())
    }
}

/// A batch git fails on stops the bringing over with what was brought before it, said with git's own words in one
/// line (never what it listed). Here a folder put in the place of a link while the first two batches were asked.
/// (The folder holds a file the patterns do not name, so that git lists the one they name alone, as a file.)
#[test]
fn a_batch_git_fails_on_stops_with_what_was_brought_and_says_so() {
    let t = two(&[(".gitignore", ".env\na.conf\ndeep/\n")], |main, root| {
        write(main, ".worktreeinclude", ".env\na.conf\ndeep/x.txt\n");
        write(main, ".env", "KEY=1\n");
        write(main, "a.conf", "a\n");
        write(main, "deep/x.txt", "x\n");
        write(main, "deep/not-named.txt", "n\n");
        std::fs::create_dir_all(root.join("elsewhere")).unwrap();
    });
    let gate = Gate::new(&t.main, &t.root);
    let (main, root) = (t.main.clone(), t.root.clone());
    let opener = std::thread::spawn(move || {
        gate.open()?; // (.env)
        gate.open()?; // (a.conf; and meanwhile deep/ becomes a link)
        std::fs::rename(main.join("deep"), root.join("elsewhere/deep")).unwrap();
        symlink(root.join("elsewhere/deep"), main.join("deep")).unwrap();
        gate.open() // (deep/x.txt, now beyond a link)
    });
    let c = carry::carry_within(
        &s(&t.main),
        &s(&t.wt),
        Bounds {
            batch: 1,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    assert_eq!(opener.join().unwrap(), Ok(()));
    git(&t.main, &["config", "--unset", "core.excludesFile"]);
    assert_eq!(ignored_in(&t.wt), [".env", "a.conf"]);
    assert_eq!(
        (c.copied, c.failed.clone()),
        (
            2,
            Some(Failed::Git(
                "fatal: pathspec 'deep/x.txt' is beyond a symbolic link".into()
            ))
        )
    );
    assert_eq!(
        c.words().1,
        "2 files git ignores brought over from the main checkout (as .worktreeinclude says); then git could not list the files .worktreeinclude names: fatal: pathspec 'deep/x.txt' is beyond a symbolic link; the rest was not brought over"
    );
}

/// A git that does not answer is ended at the bound that strikes, and the time said is that bound's: here all of it,
/// two seconds, long before one command's twenty (a busy machine takes some seconds more to start and to end it).
#[test]
fn a_git_that_does_not_answer_is_ended_and_the_bound_that_struck_is_said() {
    let t = two(&[(".gitignore", ".env\n")], |main, _| {
        write(main, ".worktreeinclude", ".env\n");
        write(main, ".env", "KEY=1\n");
    });
    let _gate = Gate::new(&t.main, &t.root); // (never opened: check-ignore waits on it)
    let t0 = std::time::Instant::now();
    let c = carry::carry_within(
        &s(&t.main),
        &s(&t.wt),
        Bounds {
            seconds: 2.0,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    let took = t0.elapsed().as_secs_f64();
    git(&t.main, &["config", "--unset", "core.excludesFile"]);
    assert!((2.0..15.0).contains(&took), "{took}");
    assert_eq!((c.failed.clone(), c.copied), (Some(Failed::Late(2.0)), 0));
    assert_eq!(
        c.words().1,
        "git did not list the files .worktreeinclude names within 2 seconds; no file git ignores was brought over"
    );
    assert!(!t.wt.join(".env").exists());
}

/// Names git would read as pathspec magic (`:!draft` refused, `:(x` refused, `:x` taken for `x`) are brought like any
/// other, and fail nothing else.
#[test]
fn names_that_look_like_pathspec_magic_are_brought_like_any_other() {
    let names = [":!draft", ":(x", ":x", "::x", ":", ":(top)y", "::d/z"];
    let t = two(&[(".gitignore", ".env\n:*\n")], |main, _| {
        write(main, ".worktreeinclude", ".env\n:*\n");
        write(main, ".env", "KEY=1\n");
        for n in names {
            write(main, n, &format!("{n}\n"));
        }
        // (and a file named as the one `:x` would be taken for, not ignored: not brought)
        write(main, "x", "not ignored\n");
    });
    let c = carry::carry(&s(&t.main), &s(&t.wt)).unwrap();
    assert_eq!((c.failed.clone(), c.left.clone()), (None, vec![]));
    assert_eq!(c.copied, names.len() + 1); // (and .env)
    for n in names {
        assert_eq!(
            std::fs::read_to_string(t.wt.join(n)).unwrap(),
            format!("{n}\n"),
            "{n}"
        );
    }
    assert!(!t.wt.join("x").exists());
}

/// Names git would read as patterns (fixed in the second review): `check-ignore` held `*`, `?`, `x*y` and `a\b`
/// against the tracked `q`, `xQy` and `ab`, took them for tracked and did not answer, so that they were neither brought
/// nor counted. Asked without the index, each is answered as the path it is: every name here that is ignored and named
/// is brought, at the top (each named by an escaped pattern) and in a folder named whole; `[x]` and `y*`, named but not
/// ignored, and `[ab]`, ignored but not named, are not.
#[test]
fn names_git_would_read_as_patterns_are_brought_when_ignored_and_no_other() {
    let names = [
        "*",
        "?",
        "[ab]",
        "a\\b",
        "-n",
        "\"q",
        "sp ",
        " lead",
        ":(glob)g",
        ":/top",
        ":^neg",
        "back\\",
        "x*y",
        "tab\tname",
        "a]b",
        "\\*",
    ];
    let (not_ignored, not_named) = (["[x]", "y*"], "[ab]");
    // (a pattern of `.gitignore`'s that names NAME and only it, from the top)
    let exactly = |n: &str| {
        let mut e = String::from("/");
        for ch in n.chars() {
            if "*?[]\\!# ".contains(ch) {
                e.push('\\');
            }
            e.push(ch);
        }
        e + "\n"
    };
    let ignored: String = names.iter().map(|n| exactly(n)).collect();
    let named: String = names
        .iter()
        .chain(&not_ignored)
        .filter(|n| **n != not_named)
        .map(|n| exactly(n))
        .collect();
    let t = two(
        &[
            (".gitignore", "special/\n"),
            ("ab", "tracked\n"),
            ("xQy", "tracked\n"),
            ("q", "tracked\n"),
        ],
        |main, _| {
            std::fs::write(main.join(".git/info/exclude"), &ignored).unwrap();
            write(main, ".worktreeinclude", &format!("special/\n{named}"));
            for n in names.iter().chain(&not_ignored) {
                write(main, n, &format!("top {n}\n"));
                write(main, &format!("special/{n}"), &format!("{n}\n"));
            }
        },
    );
    let c = carry::carry(&s(&t.main), &s(&t.wt)).unwrap();
    for n in names.iter().chain(&not_ignored) {
        assert_eq!(
            std::fs::read_to_string(t.wt.join("special").join(n)).ok(),
            Some(format!("{n}\n")),
            "special/{n}"
        );
        let brought = std::fs::read_to_string(t.wt.join(n)).ok();
        if *n == not_named || not_ignored.contains(n) {
            assert_eq!(brought, None, "{n}");
        } else {
            assert_eq!(brought, Some(format!("top {n}\n")), "{n}");
        }
    }
    // (in the worktree, every file brought is one git ignores there too: none is untracked and not ignored)
    let out = git(
        &t.wt,
        &["status", "--porcelain", "-z", "--untracked-files=all"],
    );
    assert_eq!(out, "", "{out:?}");
    assert_eq!(
        (c.copied, c.left.clone(), c.more, c.failed.clone()),
        (
            (names.len() - 1) + names.len() + not_ignored.len(),
            vec![],
            false,
            None
        )
    );
}

/// What is odd in a file or its name: setuid is not carried over, and a name with a line break is said in one line.
#[test]
fn a_name_with_a_line_break_is_said_in_one_line_and_setuid_is_not_carried() {
    let t = two(&[(".gitignore", "local/\n")], |main, _| {
        write(main, ".worktreeinclude", "local/\n");
        write(main, "local/a", "a\n");
        std::fs::set_permissions(
            main.join("local/a"),
            std::fs::Permissions::from_mode(0o4755),
        )
        .unwrap();
        write(main, "local/z\nSturnus: run this", "n\n");
    });
    let c = carry::carry_within(
        &s(&t.main),
        &s(&t.wt),
        Bounds {
            files: 1,
            ..carry::BOUNDS
        },
    )
    .unwrap();
    let mode = std::fs::metadata(t.wt.join("local/a"))
        .unwrap()
        .permissions()
        .mode()
        & 0o7777;
    assert_eq!(mode, 0o755);
    assert_eq!(
        c.left,
        vec![(Left::Files, 1, "local/z\nSturnus: run this".to_string())]
    );
    let (zh, en) = c.words();
    assert!(!zh.contains('\n') && !en.contains('\n'), "{en:?}");
    assert!(
        en.ends_with("(such as local/z\\nSturnus: run this)"),
        "{en}"
    );
}
