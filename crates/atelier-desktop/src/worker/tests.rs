use super::*;
use atelier_master::rename;
use std::{io::Read, path::Path, time::Duration};
use WorkerCommand::*;

const MASTER: &[u8] = include_bytes!("../../../../shared/fixtures/generated/master_memory.bytes");
const CARD: i64 = 10734120;

fn game(root: &Path) -> Result<PathBuf> {
    let persistent = root.join("game/Game_Data/Persistent");
    fs::create_dir_all(persistent.join("dat/AB"))?;
    let db = rusqlite::Connection::open(persistent.join("meta"))?;
    db.execute_batch(
        "CREATE TABLE a(i INTEGER,n TEXT,h TEXT,e INTEGER); CREATE TABLE r(f INTEGER,t INTEGER);
        INSERT INTO a VALUES (1,'Master/mastermemory.bytes','ABmaster',0);",
    )?;
    let master = persistent.join("dat/AB/ABmaster");
    fs::write(&master, MASTER)?;
    Ok(master)
}

struct Client {
    worker: Worker,
    state: Snapshot,
    progress: Vec<f32>,
    hidden: bool,
}
impl Client {
    fn start(data: &Path) -> Result<Self> {
        let worker = Worker::spawn(egui::Context::default(), Some(data.to_owned()))?;
        Ok(Self {
            worker,
            state: Snapshot::default(),
            progress: vec![],
            hidden: false,
        })
    }
    fn run(&mut self, command: WorkerCommand) -> Result<Output> {
        self.progress.clear();
        self.worker.commands.send(command)?;
        loop {
            match self.worker.events.recv_timeout(Duration::from_secs(20))? {
                WorkerEvent::State(state) => self.state = state,
                WorkerEvent::Guide { hidden, text } => {
                    self.hidden = hidden;
                    assert!(text.contains("使用指南"));
                }
                WorkerEvent::TransferProgress { percent, label } => {
                    assert!(!label.is_empty());
                    self.progress.push(percent);
                }
                WorkerEvent::Finished(result) => return result.map_err(anyhow::Error::msg),
                _ => {}
            }
        }
    }
    fn transfer(&mut self, action: PackAction, path: Option<PathBuf>) -> Result<()> {
        self.run(TransferPack {
            action,
            scope: PackScope {
                cards: true,
                ..Default::default()
            },
            single_card: None,
            path,
        })?;
        assert_eq!(self.progress.first(), Some(&0.));
        assert_eq!(self.progress.last(), Some(&100.));
        assert!(self.progress.len() >= 3);
        Ok(())
    }
}

#[test]
fn worker_migrates_switches_transfers_and_exports_redacted_diagnostics() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let master = game(&root)?;
    let data = root.join("data");
    let mut client = Client::start(&data)?;
    client.run(Bootstrap)?;
    assert!(!client.state.connected && !client.hidden);
    client.run(SetGuideHidden(true))?;
    assert!(data.join("guide-hidden").is_file());
    client.run(SetGuideHidden(false))?;
    assert!(!data.join("guide-hidden").exists());

    let backup = root.join("backup");
    fs::create_dir_all(data.join("备份/10734120"))?;
    fs::write(data.join("备份/10734120/ABmaster"), MASTER)?;
    fs::write(
        &master,
        rename::rename_card(MASTER, CARD, "自定义卡名", None)?,
    )?;
    client.run(SaveSettings {
        game_path: Some(root.join("game")),
        backup_path: backup.clone(),
    })?;
    assert!(client.state.connected && client.state.counts[0] > 0);
    assert_eq!(fs::read(backup.join("10734120/ABmaster"))?, MASTER);
    assert!(client.state.recovery.legacy_available);
    client.run(ReplayMaster {
        force: false,
        migrate: true,
    })?;
    assert!(client.state.recovery.tracked > 0);
    fs::create_dir_all(data.join("profiles/global"))?;
    fs::write(
        data.join("profiles/global/settings.json"),
        r#"{"gamePath":""}"#,
    )?;
    client.run(SwitchServer(ServerMode::Global))?;
    assert_eq!(client.state.server, ServerMode::Global);
    assert!(!client.state.connected);
    client.run(SwitchServer(ServerMode::Cn))?;
    assert!(client.state.connected);
    let pack = root.join("changes.zip");
    client.transfer(PackAction::Export, Some(pack.clone()))?;
    client.transfer(PackAction::Restore, None)?;
    assert_eq!(fs::read(&master)?, MASTER);
    client.transfer(PackAction::Import, Some(pack))?;
    assert_eq!(rename::card_name(&fs::read(master)?, CARD)?, "自定义卡名");

    let Output::Preview(json) = client.run(LoadDiagnosticPreview)? else {
        panic!("expected preview");
    };
    assert!(!json.contains(&root.display().to_string()));
    let target = root.join("diagnostics.zip");
    client.run(ExportDiagnostics {
        description: "问题 token=private_test".into(),
        min_level: "WARN".into(),
        target_path: target.clone(),
    })?;
    let mut zip = zip::ZipArchive::new(fs::File::open(target)?)?;
    let mut description = String::new();
    zip.by_name("问题描述.txt")?
        .read_to_string(&mut description)?;
    assert!(description.contains("问题") && !description.contains("private_test"));
    Ok(())
}

#[test]
fn bootstrap_reconnects_and_survives_invalid_settings_update() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    game(&root)?;
    let data = root.join("profile");
    fs::create_dir(&data)?;
    fs::write(data.join("guide-hidden"), [])?;
    fs::write(
        data.join("settings.json"),
        serde_json::to_vec(&serde_json::json!({"gamePath":root.join("game")}))?,
    )?;
    let mut client = Client::start(&data)?;
    client.run(Bootstrap)?;
    assert!(client.state.connected && client.hidden);
    assert!(client
        .run(SaveSettings {
            game_path: Some(root.join("wrong")),
            backup_path: root.join("backup")
        })
        .is_err());
    client.run(ReplayMaster {
        force: false,
        migrate: false,
    })?;
    assert!(client.state.connected);
    Ok(())
}

#[test]
fn permission_error_suggests_closing_game() {
    let error = io::Error::from(io::ErrorKind::PermissionDenied);
    assert!(error_message(&error.into()).contains("关闭游戏客户端"));
}
