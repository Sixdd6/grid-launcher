use super::*;
use crate::stores::itch::launch::{HostArch, HostOs};
use crate::stores::itch::types::{Progress, TaskStarted};

const LINUX: Host = Host {
    os: HostOs::Linux,
    arch: HostArch::Amd64,
};
const WINDOWS: Host = Host {
    os: HostOs::Windows,
    arch: HostArch::Amd64,
};

fn up(id: i64, windows: Option<&str>, linux: Option<&str>) -> Upload {
    Upload {
        id,
        filename: format!("frog-{id}.zip"),
        size: 1000 + id,
        kind: "default".into(),
        platforms: Platforms {
            windows: windows.map(str::to_string),
            linux: linux.map(str::to_string),
            osx: None,
        },
        ..Default::default()
    }
}

fn pick(
    uploads: Vec<Upload>,
    incompatible: Vec<Upload>,
    host: Host,
) -> Option<(i64, TargetPlatform)> {
    pick_default_upload(
        &Uploads {
            game: None,
            uploads,
            incompatible_uploads: incompatible,
        },
        host,
    )
    .map(|(upload, platform)| (upload.id, platform))
}

#[test]
fn a_native_build_beats_a_windows_build_on_linux() {
    let windows = up(9, Some("all"), None);
    let linux = up(1, None, Some("amd64"));
    assert_eq!(
        pick(vec![linux.clone()], vec![windows.clone()], LINUX),
        Some((1, TargetPlatform::Linux))
    );
    // Only Windows: it runs through Proton (butler files it as incompatible).
    assert_eq!(
        pick(vec![], vec![windows.clone()], LINUX),
        Some((9, TargetPlatform::Windows))
    );
    assert_eq!(
        pick(vec![windows.clone()], vec![linux], WINDOWS),
        Some((9, TargetPlatform::Windows))
    );
    let mac = Host {
        os: HostOs::Macos,
        arch: HostArch::Arm64,
    };
    assert_eq!(pick(vec![], vec![windows], mac), None, "no Proton on macOS");
}

#[test]
fn non_game_uploads_and_preorders_are_skipped() {
    let mut uploads = Vec::new();
    for (id, kind) in SKIPPED_UPLOAD_KINDS.iter().enumerate() {
        let mut u = up(100 + id as i64, None, Some("all"));
        u.kind = (*kind).to_string();
        uploads.push(u);
    }
    let mut preorder = up(200, None, Some("all"));
    preorder.preorder = true;
    uploads.push(preorder);
    assert_eq!(pick(uploads.clone(), vec![], LINUX), None);
    let mut other = up(5, None, Some("all"));
    other.kind = "other".into();
    uploads.push(other);
    assert_eq!(
        pick(uploads, vec![], LINUX),
        Some((5, TargetPlatform::Linux))
    );
}

#[test]
fn a_full_game_then_the_hosts_arch_then_the_newest() {
    let mut demo = up(50, None, Some("all"));
    demo.demo = true;
    let full = up(10, None, Some("all"));
    assert_eq!(pick(vec![demo.clone(), full], vec![], LINUX).unwrap().0, 10);
    assert_eq!(
        pick(vec![demo], vec![], LINUX).unwrap().0,
        50,
        "a demo beats nothing"
    );
    let x86 = up(30, None, Some("386"));
    let x64 = up(20, None, Some("amd64"));
    assert_eq!(pick(vec![x86.clone(), x64], vec![], LINUX).unwrap().0, 20);
    let newer = up(40, None, Some("all"));
    assert_eq!(pick(vec![x86, newer], vec![], LINUX).unwrap().0, 40);
    let a = up(60, None, Some("all"));
    let b = up(61, None, Some("all"));
    assert_eq!(pick(vec![a, b], vec![], LINUX).unwrap().0, 61);
}

#[test]
fn locations_match_by_path() {
    let locations = [
        InstallLocation {
            id: "a".into(),
            path: "/games/other".into(),
        },
        InstallLocation {
            id: "b".into(),
            path: "/games/itch.io/".into(),
        },
    ];
    assert_eq!(
        location_id(&locations, Path::new("/games/itch.io")),
        Some("b".into())
    );
    assert_eq!(location_id(&locations, Path::new("/games")), None);
    assert_eq!(location_id(&[], Path::new("/games")), None);
}

#[test]
fn progress_follows_the_task_size_and_clamps() {
    let mut tracker = ProgressTracker { total: 100 };
    assert_eq!(
        tracker.on(&InstallEvent::TaskStarted(TaskStarted {
            total_size: 1000,
            ..Default::default()
        })),
        Some((0, 1000, 0.0))
    );
    assert_eq!(
        tracker.on(&InstallEvent::Progress(Progress {
            progress: 0.25,
            eta: 3.0,
            bps: 64.0,
        })),
        Some((250, 1000, 64.0))
    );
    assert_eq!(
        tracker.on(&InstallEvent::Progress(Progress {
            progress: 7.0,
            eta: 0.0,
            bps: f64::NAN,
        })),
        Some((1000, 1000, 0.0))
    );
    assert_eq!(
        tracker.on(&InstallEvent::TaskSucceeded),
        Some((1000, 1000, 0.0))
    );
    let mut unsized_task = ProgressTracker { total: 500 };
    unsized_task.on(&InstallEvent::TaskStarted(TaskStarted::default()));
    assert_eq!(unsized_task.total, 500, "no size: the upload's stays");
}

#[test]
fn remove_inside_never_touches_the_root_or_outside() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("itch.io");
    let game = root.join("frog");
    fs::create_dir_all(&game).unwrap();
    remove_inside(&root, &root);
    assert!(root.is_dir());
    remove_inside(dir.path(), &root);
    assert!(dir.path().is_dir());
    remove_inside(&game, &root);
    assert!(!game.exists());
}

// --- the jobs against a fake butlerd -------------------------------------------------

// A Windows host runs setup programs natively: these script Wine's `Z:` paths.
#[cfg(not(windows))]
mod jobs {
    use super::*;
    use crate::stores::itch::update::ItchUpdate;
    use crate::stores::offline::exe::NSIS_SIGNATURE;
    use crate::stores::offline::exec::{InstallerCommand, InstallerProcess};
    use secrecy::SecretString;
    use serde_json::{json, Value};
    use std::io;
    use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
    use tokio::net::tcp::OwnedWriteHalf;
    use tokio::net::TcpListener;

    const SECRET: &str = "FAKE-STORE-TOKEN-not-real";

    /// How the fake answers one request.
    enum Reply {
        Ok(Value),
        /// Notifications first, then the result.
        Notify(Vec<(&'static str, Value)>, Value),
        Err(&'static str),
        /// No answer until `Install.Cancel` comes.
        Hang,
    }

    type Handler = Arc<dyn Fn(&str, &Value) -> Reply + Send + Sync>;
    type Calls = Arc<Mutex<Vec<(String, Value)>>>;

    async fn send(w: &mut OwnedWriteHalf, message: Value) {
        let mut line = message.to_string();
        line.push('\n');
        w.write_all(line.as_bytes()).await.unwrap();
    }

    /// A butlerd on a loopback port that answers through `handler` and
    /// records every call but `Meta.Authenticate`.
    async fn fake(handler: Handler, calls: Calls) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        tokio::spawn(async move {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let (r, mut w) = stream.into_split();
            let mut lines = BufReader::new(r).lines();
            let mut hung: Option<Value> = None;
            while let Ok(Some(line)) = lines.next_line().await {
                let msg: Value = serde_json::from_str(&line).unwrap();
                let method = msg["method"].as_str().unwrap_or("").to_string();
                let id = msg["id"].clone();
                let params = msg["params"].clone();
                if method == "Meta.Authenticate" {
                    assert_eq!(params["secret"], SECRET);
                    send(
                        &mut w,
                        json!({"jsonrpc":"2.0","id":id,"result":{"ok":true}}),
                    )
                    .await;
                    continue;
                }
                calls.lock().unwrap().push((method.clone(), params.clone()));
                if method == "Install.Cancel" {
                    let did = hung.is_some();
                    send(
                        &mut w,
                        json!({"jsonrpc":"2.0","id":id,"result":{"didCancel":did}}),
                    )
                    .await;
                    if let Some(perform) = hung.take() {
                        send(
                            &mut w,
                            json!({"jsonrpc":"2.0","id":perform,
                                "error":{"code":-32000,"message":"operation was cancelled"}}),
                        )
                        .await;
                    }
                    continue;
                }
                match handler(&method, &params) {
                    Reply::Ok(result) => {
                        send(&mut w, json!({"jsonrpc":"2.0","id":id,"result":result})).await;
                    }
                    Reply::Notify(notes, result) => {
                        for (name, note) in notes {
                            send(&mut w, json!({"jsonrpc":"2.0","method":name,"params":note}))
                                .await;
                        }
                        send(&mut w, json!({"jsonrpc":"2.0","id":id,"result":result})).await;
                    }
                    Reply::Err(message) => {
                        send(
                            &mut w,
                            json!({"jsonrpc":"2.0","id":id,
                                "error":{"code":-32000,"message":message}}),
                        )
                        .await;
                    }
                    Reply::Hang => hung = Some(id),
                }
            }
        });
        addr
    }

    struct Done(Option<i32>);

    impl InstallerProcess for Done {
        fn try_wait(&mut self) -> io::Result<Option<Option<i32>>> {
            Ok(Some(self.0))
        }
        fn kill(&mut self) {}
    }

    /// Exits every setup run with `exit`; a success writes `Frog.exe` into
    /// the NSIS `/D=` folder.
    struct Setup {
        exit: Mutex<Option<i32>>,
        runs: Mutex<Vec<Vec<String>>>,
    }

    impl InstallerSpawner for Setup {
        fn spawn(&self, cmd: &InstallerCommand) -> io::Result<Box<dyn InstallerProcess>> {
            self.runs.lock().unwrap().push(cmd.argv.clone());
            let exit = *self.exit.lock().unwrap();
            if exit == Some(0) {
                if let Some(dir) = cmd.argv.iter().find_map(|a| a.strip_prefix("/D=")) {
                    let dir = dir.strip_prefix("Z:").unwrap_or(dir).replace('\\', "/");
                    fs::create_dir_all(&dir)?;
                    fs::write(Path::new(&dir).join("Frog.exe"), b"MZ")?;
                    fs::write(Path::new(&dir).join("unins000.exe"), b"MZ")?;
                }
            }
            Ok(Box::new(Done(exit)))
        }
    }

    struct Sink {
        phases: Vec<JobPhase>,
    }

    impl StoreProgressSink for Sink {
        fn progress(&mut self, _done: u64, _total: u64) {}
        fn phase(&mut self, phase: JobPhase) {
            self.phases.push(phase);
        }
    }

    fn nsis() -> Vec<u8> {
        let mut bytes = b"MZ".to_vec();
        bytes.resize(512, 0);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes.extend_from_slice(&NSIS_SIGNATURE);
        bytes.resize(2048, 0);
        bytes
    }

    struct Env {
        _rt: tokio::runtime::Runtime,
        _dir: tempfile::TempDir,
        root: PathBuf,
        calls: Calls,
        ctx: ItchJobCtx,
        setup: Arc<Setup>,
    }

    impl Env {
        fn called(&self, method: &str) -> Vec<Value> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|(m, _)| m == method)
                .map(|(_, p)| p.clone())
                .collect()
        }

        fn row(&self) -> Option<InstalledGame> {
            self.ctx.registry.find_store(StoreKind::Itch, "48").unwrap()
        }
    }

    /// A fake butler whose `Install.Perform` writes `files` into the
    /// install folder (`<root>/frog-pond`) and whose `Launch.GetTargets`
    /// answers `targets`. Setup programs exit with `setup_exit`.
    fn env(
        files: Vec<(&'static str, Vec<u8>)>,
        targets: fn(&Path) -> Value,
        setup_exit: Option<i32>,
    ) -> Env {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("itch.io");
        let folder = root.join("frog-pond");
        let calls: Calls = Arc::new(Mutex::new(Vec::new()));
        let targets = targets(&folder);
        let root_text = root.to_string_lossy().into_owned();
        let folder_text = folder.to_string_lossy().into_owned();
        let handler: Handler = Arc::new(move |method, params| match method {
            "Install.Locations.List" => Reply::Ok(json!({"installLocations": []})),
            "Install.Locations.Add" => {
                assert_eq!(params["path"], root_text.as_str());
                Reply::Ok(json!({"installLocation": {"id": "loc-1", "path": root_text}}))
            }
            "Install.Queue" => Reply::Ok(json!({
                "id": "op-1",
                "caveId": "cave-1",
                "installFolder": folder_text,
                "stagingFolder": format!("{root_text}/.staging"),
            })),
            "Install.Perform" => {
                for (name, bytes) in &files {
                    let path = Path::new(&folder_text).join(name);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, bytes).unwrap();
                }
                Reply::Notify(
                    vec![
                        (
                            "TaskStarted",
                            json!({"type": "download", "totalSize": 1000}),
                        ),
                        (
                            "Progress",
                            json!({"progress": 0.5, "eta": 1.0, "bps": 10.0}),
                        ),
                        ("TaskSucceeded", json!({})),
                    ],
                    json!({"caveId": "cave-1"}),
                )
            }
            "Launch.GetTargets" => Reply::Ok(json!({ "targets": targets.clone() })),
            "Uninstall.Perform" => {
                let _ = fs::remove_dir_all(&folder_text);
                Reply::Ok(json!({}))
            }
            _ => Reply::Err("not in this test"),
        });
        let addr = rt.block_on(fake(handler, calls.clone()));
        let client = rt
            .block_on(Client::connect(&addr, &SecretString::from(SECRET)))
            .unwrap();
        let registry = Arc::new(Registry::open(&dir.path().join("reg.db")).unwrap());
        let setup = Arc::new(Setup {
            exit: Mutex::new(setup_exit),
            runs: Mutex::new(Vec::new()),
        });
        let mut ctx = ItchJobCtx::new(
            registry,
            client,
            rt.handle().clone(),
            7,
            root.clone(),
            "wine".into(),
            Arc::new(|| false),
        );
        ctx.spawner = setup.clone();
        ctx.watch = Watch {
            stall: Duration::from_secs(5),
            poll: Duration::from_millis(1),
        };
        ctx.host = LINUX;
        Env {
            _rt: rt,
            _dir: dir,
            root,
            calls,
            ctx,
            setup,
        }
    }

    fn request(upload: Upload) -> ItchInstallRequest {
        ItchInstallRequest {
            game: Game {
                id: 48,
                title: "Frog Pond".into(),
                short_text: "Ribbit.".into(),
                ..Default::default()
            },
            upload,
            download_key_id: Some(77),
            compat_tool: String::new(),
        }
    }

    fn linux_target(folder: &Path) -> Value {
        json!([{
            "action": {"name": "Play", "path": "frog.x86_64", "args": ["--windowed"]},
            "strategy": {
                "strategy": "native",
                "fullTargetPath": folder.join("frog.x86_64").to_string_lossy(),
                "candidate": {"path": "frog.x86_64", "flavor": "linux", "arch": "amd64"}
            }
        }])
    }

    fn no_targets(_: &Path) -> Value {
        json!([])
    }

    fn elf() -> Vec<(&'static str, Vec<u8>)> {
        vec![("frog.x86_64", b"\x7fELF....".to_vec())]
    }

    #[test]
    fn a_linux_install_reports_progress_and_writes_the_row() {
        let env = env(elf(), linux_target, None);
        let folder = env.root.join("frog-pond");
        let mut upload = up(1207, None, Some("amd64"));
        upload.display_name = "Frog (Linux)".into();
        upload.build = Some(Build {
            id: 9001,
            version: 3,
            user_version: "1.0.3".into(),
            ..Default::default()
        });
        let job = install_job(request(upload), env.ctx.clone());
        assert_eq!(job.store_id, "48");
        assert_eq!(job.title, "Frog Pond");
        assert_eq!(job.op, StoreOp::Install);
        let mut reports = Vec::new();
        job.runner
            .download(&AtomicBool::new(false), &mut |d, t, s| {
                reports.push((d, t, s))
            })
            .unwrap();
        assert!(reports.contains(&(500, 1000, 10.0)), "{reports:?}");
        assert_eq!(reports.last(), Some(&(1000, 1000, 0.0)));
        let queue = &env.called("Install.Queue")[0];
        assert_eq!(queue["reason"], "install");
        assert_eq!(queue["installLocationId"], "loc-1");
        assert_eq!(queue["profileId"], 7);
        assert_eq!(queue["upload"]["id"], 1207);
        assert_eq!(queue["build"]["id"], 9001);
        let mut sink = Sink { phases: Vec::new() };
        let warning = job.runner.finalize(&mut sink).unwrap();
        assert_eq!(warning, "");
        let row = env.row().expect("the row");
        assert_eq!(
            PathBuf::from(&row.native_executable_path),
            folder.join("frog.x86_64")
        );
        assert_eq!(row.native_launch_parameters, "--windowed");
        assert_eq!(row.platform_slug, "linux");
        assert_eq!(row.native_wineprefix, "");
        assert_eq!(row.revision, "1.0.3");
        let meta = ItchMeta::from_json(&row.store_meta);
        assert_eq!(meta.cave_id, "cave-1");
        assert_eq!(meta.upload_id, 1207);
        assert_eq!(meta.build_id, Some(9001));
        assert_eq!(meta.download_key_id, Some(77));
        assert_eq!(meta.platform, "linux");
        assert!(!meta.via_installer);
        assert_eq!(meta.launch_target.path, "frog.x86_64");
        assert_eq!(meta.install_dir, folder.to_string_lossy());
        assert!(row.filesize_bytes > 0);
    }

    #[test]
    fn a_windows_build_without_butler_targets_runs_through_proton() {
        let env = env(
            vec![
                ("Frog.exe", b"MZ".to_vec()),
                ("Frog_Data/level0", b"x".to_vec()),
                ("UnityCrashHandler64.exe", b"MZ".to_vec()),
            ],
            no_targets,
            None,
        );
        let job = install_job(request(up(5, Some("all"), None)), env.ctx.clone());
        job.runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap();
        let mut sink = Sink { phases: Vec::new() };
        job.runner.finalize(&mut sink).unwrap();
        let row = env.row().unwrap();
        let folder = env.root.join("frog-pond");
        assert_eq!(
            PathBuf::from(&row.native_executable_path),
            folder.join("Frog.exe")
        );
        assert_eq!(row.platform_slug, "win");
        assert_eq!(row.native_compat_tool, "wine");
        let prefix = folder.join("prefix");
        assert_eq!(row.native_wineprefix, prefix.to_string_lossy());
        assert!(prefix.is_dir());
        let meta = ItchMeta::from_json(&row.store_meta);
        assert_eq!(meta.platform, "windows");
        assert_eq!(meta.prefix.as_deref(), Some(&*prefix.to_string_lossy()));
        assert!(!env.called("Launch.GetTargets").is_empty());
    }

    #[test]
    fn a_setup_program_installs_into_the_game_folder() {
        let env = env(vec![("FrogSetup.exe", nsis())], no_targets, Some(0));
        let mut upload = up(5, Some("all"), None);
        upload.filename = "FrogSetup.exe".into();
        let job = install_job(request(upload), env.ctx.clone());
        job.runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap();
        let mut sink = Sink { phases: Vec::new() };
        job.runner.finalize(&mut sink).unwrap();
        assert!(sink.phases.contains(&JobPhase::InstallerSilent));
        assert!(env.called("Launch.GetTargets").is_empty());
        let runs = env.setup.runs.lock().unwrap().clone();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0][runs[0].len() - 2], "/S");
        let folder = env.root.join("frog-pond");
        let game = folder.join("game");
        assert!(
            !folder.join("FrogSetup.exe").exists(),
            "the setup file goes"
        );
        let row = env.row().unwrap();
        assert_eq!(
            PathBuf::from(&row.native_executable_path),
            game.join("Frog.exe")
        );
        assert_eq!(row.extracted_dir, game.to_string_lossy());
        assert_eq!(row.platform_slug, "win");
        let meta = ItchMeta::from_json(&row.store_meta);
        assert!(meta.via_installer);
        assert_eq!(meta.launch_target.path, "game/Frog.exe");
        assert_eq!(
            meta.prefix.as_deref(),
            Some(&*game.join("prefix").to_string_lossy())
        );
        assert_eq!(meta.install_dir, folder.to_string_lossy());
    }

    #[test]
    fn a_failed_setup_leaves_no_row_and_no_cave_but_keeps_the_setup() {
        let env = env(vec![("FrogSetup.exe", nsis())], no_targets, Some(2));
        let job = install_job(request(up(5, Some("all"), None)), env.ctx.clone());
        job.runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap();
        let mut sink = Sink { phases: Vec::new() };
        let error = job.runner.finalize(&mut sink).unwrap_err();
        assert!(
            matches!(
                error,
                LibraryError::InstallerSilentFailed { kept: true, .. }
            ),
            "{error:?}"
        );
        assert!(error.to_string().ends_with("The installer was kept."));
        assert_eq!(env.called("Uninstall.Perform")[0]["caveId"], "cave-1");
        assert!(!env.root.join("frog-pond").exists());
        assert!(env.row().is_none());
        // The setup program survives the roll back, where Delete finds it.
        let kept = kept_setup_path(&env.root, 48, "FrogSetup.exe");
        assert_eq!(job.runner.kept_installer(), vec![kept.clone()]);
        assert_eq!(fs::read(&kept).unwrap(), nsis());
    }

    #[test]
    fn a_setup_with_no_silent_mode_fails_with_its_reason_and_is_kept() {
        // A setup program GRID can't name: no silent run, and TV mode opens
        // no window.
        let env = env(
            vec![("FrogSetup.exe", b"MZ no silent mode".to_vec())],
            no_targets,
            Some(0),
        );
        let mut upload = up(5, Some("all"), None);
        upload.filename = "FrogSetup.exe".into();
        let job = install_job(request(upload), env.ctx.clone());
        job.runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap();
        let mut sink = Sink { phases: Vec::new() };
        let error = job.runner.finalize(&mut sink).unwrap_err();
        assert!(
            matches!(
                error,
                LibraryError::InstallerSilentFailed {
                    reason: crate::stores::offline::InstallerReason::NoSilentMode,
                    kept: true,
                }
            ),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            "Couldn't run the installer silently: its setup program has no silent mode. \
             The installer was kept."
        );
        let failure = crate::library::queue::JobFailure::from_error(&error).unwrap();
        assert_eq!(failure.reason, "its setup program has no silent mode");
        assert_eq!(
            failure.reason_code,
            Some(crate::stores::offline::InstallerReason::NoSilentMode)
        );
        assert!(env.setup.runs.lock().unwrap().is_empty(), "nothing ran");
        // butler's cave and the folder are rolled back; the setup program
        // was moved out first.
        assert_eq!(env.called("Uninstall.Perform")[0]["caveId"], "cave-1");
        assert!(!env.root.join("frog-pond").exists());
        assert!(env.row().is_none());
        let kept = kept_setup_path(&env.root, 48, "FrogSetup.exe");
        assert_eq!(fs::read(&kept).unwrap(), b"MZ no silent mode");
        assert_eq!(job.runner.kept_installer(), vec![kept]);
    }

    #[test]
    fn a_retry_that_installs_deletes_the_kept_setup() {
        let env = env(vec![("FrogSetup.exe", nsis())], no_targets, Some(2));
        let mut upload = up(5, Some("all"), None);
        upload.filename = "FrogSetup.exe".into();
        let job = install_job(request(upload), env.ctx.clone());
        job.runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap();
        let mut sink = Sink { phases: Vec::new() };
        job.runner.finalize(&mut sink).unwrap_err();
        let kept = kept_setup_path(&env.root, 48, "FrogSetup.exe");
        assert!(kept.is_file());
        // The same runner again (Downloads' Retry): the setup program
        // installs this time and the kept one goes.
        *env.setup.exit.lock().unwrap() = Some(0);
        job.runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap();
        job.runner.finalize(&mut sink).unwrap();
        assert!(env.row().is_some());
        assert!(!kept.exists());
        assert!(job.runner.kept_installer().is_empty());
    }

    #[test]
    fn a_cancelled_or_failed_setup_window_keeps_nothing() {
        // Desktop mode: the window's cancel and its error both roll the
        // fresh install back with the setup program ("The download was
        // removed."); only a silent failure keeps it.
        for (exit, cancelled) in [(Some(2), true), (Some(9), false)] {
            let env = env(
                vec![("FrogSetup.exe", b"MZ no silent mode".to_vec())],
                no_targets,
                exit,
            );
            let mut ctx = env.ctx.clone();
            ctx.wizard_allowed = Arc::new(|| true);
            let mut upload = up(5, Some("all"), None);
            upload.filename = "FrogSetup.exe".into();
            let job = install_job(request(upload), ctx);
            job.runner
                .download(&AtomicBool::new(false), &mut |_, _, _| {})
                .unwrap();
            let mut sink = Sink { phases: Vec::new() };
            let error = job.runner.finalize(&mut sink).unwrap_err();
            if cancelled {
                assert!(matches!(error, LibraryError::Cancelled), "{error:?}");
            } else {
                assert!(matches!(error, LibraryError::InstallerExit(9)), "{error:?}");
            }
            assert!(job.runner.kept_installer().is_empty());
            assert!(!env.root.join("frog-pond").exists());
            assert!(!kept_setup_path(&env.root, 48, "FrogSetup.exe").exists());
        }
    }

    #[test]
    fn a_cancel_stops_butler_and_ends_cancelled() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let calls: Calls = Arc::new(Mutex::new(Vec::new()));
        let folder = dir.path().join("itch.io").join("frog");
        let folder_text = folder.to_string_lossy().into_owned();
        let handler: Handler = Arc::new(move |method, _| match method {
            "Install.Locations.List" => Reply::Ok(json!({"installLocations": [
                {"id": "loc-1", "path": Path::new(&folder_text).parent().unwrap()}
            ]})),
            "Install.Queue" => Reply::Ok(json!({
                "id": "op-9", "caveId": "cave-9", "installFolder": folder_text,
                "stagingFolder": "/tmp/staging"
            })),
            "Install.Perform" => Reply::Hang,
            _ => Reply::Err("not in this test"),
        });
        let addr = rt.block_on(fake(handler, calls.clone()));
        let client = rt
            .block_on(Client::connect(&addr, &SecretString::from(SECRET)))
            .unwrap();
        let ctx = ItchJobCtx::new(
            Arc::new(Registry::open(&dir.path().join("reg.db")).unwrap()),
            client,
            rt.handle().clone(),
            7,
            dir.path().join("itch.io"),
            String::new(),
            Arc::new(|| false),
        );
        let job = install_job(request(up(5, None, Some("all"))), ctx);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::Relaxed);
        });
        let result = job.runner.download(&cancel, &mut |_, _, _| {});
        stopper.join().unwrap();
        assert!(matches!(result, Err(LibraryError::Cancelled)), "{result:?}");
        let cancels: Vec<Value> = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(m, _)| m == "Install.Cancel")
            .map(|(_, p)| p.clone())
            .collect();
        assert_eq!(cancels, [json!({"id": "op-9"})]);
    }

    #[test]
    fn an_update_queues_the_cave_and_keeps_the_users_program() {
        let env = env(elf(), no_targets, None);
        let folder = env.root.join("frog-pond");
        fs::create_dir_all(&folder).unwrap();
        let pinned = folder.join("tools").join("launcher.sh");
        let old_meta = ItchMeta {
            game_id: 48,
            upload_id: 5,
            cave_id: "cave-1".into(),
            platform: "linux".into(),
            install_dir: folder.to_string_lossy().into_owned(),
            version_label: "1.0".into(),
            ..Default::default()
        };
        let old = InstalledGame {
            title: "Frog Pond (my name)".into(),
            platform: "itch.io".into(),
            source: crate::stores::GameSource::Store(StoreKind::Itch),
            store_id: "48".into(),
            store_meta: old_meta.to_json(),
            native_executable_path: pinned.to_string_lossy().into_owned(),
            native_launch_source: LAUNCH_SOURCE_USER.into(),
            cover_small_path: "/art/frog.png".into(),
            ..Default::default()
        };
        env.ctx.registry.upsert_store(&old).unwrap();
        let mut new_upload = up(6, None, Some("all"));
        new_upload.display_name = "Frog 1.1".into();
        let update = ItchUpdate {
            store_id: "48".into(),
            cave_id: "cave-1".into(),
            version_label: "Frog 1.1".into(),
            upload: new_upload,
            build: None,
        };
        let job = update_job(&old, &update, env.ctx.clone());
        assert_eq!(job.op, StoreOp::Update);
        assert_eq!(job.store_id, "48");
        job.runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap();
        let queue = &env.called("Install.Queue")[0];
        assert_eq!(queue["caveId"], "cave-1");
        assert_eq!(queue["reason"], "update");
        assert!(queue.get("installLocationId").is_none());
        assert!(env.called("Install.Locations.List").is_empty());
        let mut sink = Sink { phases: Vec::new() };
        job.runner.finalize(&mut sink).unwrap();
        let row = env.row().unwrap();
        assert_eq!(row.title, "Frog Pond (my name)");
        assert_eq!(row.native_executable_path, pinned.to_string_lossy());
        assert_eq!(row.cover_small_path, "/art/frog.png");
        assert_eq!(row.revision, "Frog 1.1");
        let meta = ItchMeta::from_json(&row.store_meta);
        assert_eq!(meta.upload_id, 6);
        assert_eq!(meta.launch_target.path, "frog.x86_64", "GRID's own find");
    }

    #[test]
    fn uninstall_removes_the_cave_the_folder_and_the_row() {
        let env = env(elf(), no_targets, None);
        let folder = env.root.join("frog-pond");
        let job = install_job(request(up(5, None, Some("all"))), env.ctx.clone());
        job.runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap();
        job.runner
            .finalize(&mut Sink { phases: Vec::new() })
            .unwrap();
        // GRID's own files beside butler's (a prefix, a save).
        fs::create_dir_all(folder.join("prefix")).unwrap();
        uninstall(&env.ctx, "48").unwrap();
        assert_eq!(env.called("Uninstall.Perform")[0]["caveId"], "cave-1");
        assert!(!folder.exists());
        assert!(env.row().is_none());
        assert!(matches!(
            uninstall(&env.ctx, "48"),
            Err(StoreError::Refused(_))
        ));
    }
}
