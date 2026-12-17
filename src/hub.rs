#[cfg(windows)]
mod picker;
use crate::{
    menu::widgets::*,
    pixel_text::label_shadow,
    profile::{Profile, Store},
    transfer::{Action, ResultMsg},
    update,
};
use macroquad::prelude::*;
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver},
    },
};

pub struct Hub {
    pending: Option<Profile>,
    importing: Option<Profile>,
    queued: Option<u32>,
    pub store: Store,
    pub open: bool,
    fresh_focus: bool,
    names: Vec<String>,
    index: usize,
    input: String,
    password: Option<String>,
    notice: String,
    confirm: bool,
    cloud: Option<Receiver<ResultMsg>>,
    official: Option<u32>,
    retry_at: Option<std::time::Instant>,
    updates: Receiver<Option<update::Manifest>>,
    manifest: Option<update::Manifest>,
    install: Option<Receiver<bool>>,
    progress: Arc<AtomicUsize>,
    hover: UiHoverTracker,
    scroll: usize,
}
fn job<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx
}
fn text(s: &str, x: f32, y: f32) {
    label_shadow(s, x, y, 0.68, IVORY)
}
impl Hub {
    pub fn new() -> Self {
        Self {
            pending: None,
            importing: None,
            queued: None,
            store: Store(crate::balance::config_root().join("profiles")),
            open: false,
            fresh_focus: false,
            names: vec![],
            index: 0,
            input: String::new(),
            password: None,
            notice: String::new(),
            confirm: false,
            cloud: Some(job(|| crate::transfer::cloud(Action::Check))),
            official: None,
            retry_at: None,
            updates: job(update::check),
            manifest: None,
            install: None,
            progress: Default::default(),
            hover: Default::default(),
            scroll: 0,
        }
    }
    pub fn show(&mut self) {
        self.open = true;
        self.fresh_focus = true;
        self.names = self.store.list();
        self.index = self
            .names
            .iter()
            .position(|n| Some(n) == self.store.active().as_ref())
            .unwrap_or(0);
        self.input.clear();
        self.confirm = false;
        self.official = None;
    }
    #[cfg(any(windows, test))]
    pub fn editing_name(&self) -> bool {
        self.open && self.password.is_none() && self.official.is_none() && self.manifest.is_none()
    }
    pub fn blocking(&self) -> bool {
        self.open || self.manifest.is_some() || self.official.is_some()
    }
    fn btn(&mut self, p: Vec2, i: u64, x: f32, y: f32, w: f32, label: &str) -> bool {
        rpg_button(
            Rect::new(x, y, w, 19.),
            label,
            if i == 1 {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Ghost
            },
            false,
            p,
            is_mouse_button_pressed(MouseButton::Left),
            &mut self.hover,
            i,
        )
        .0
    }
    fn apply_new(&mut self, n: &str, p: &Profile) -> io::Result<Profile> {
        self.store.save(n, p, true)?;
        self.store.select(n).inspect_err(|_| {
            if let Ok(path) = self.store.path(n) {
                let _ = std::fs::remove_file(path);
            }
        })
    }
    fn share(
        &mut self,
        export: bool,
        choose: impl FnOnce(Option<&str>) -> io::Result<Option<std::path::PathBuf>>,
    ) -> io::Result<()> {
        let selected = if export {
            Some(
                self.names
                    .get(self.index)
                    .ok_or(io::ErrorKind::NotFound)?
                    .as_str(),
            )
        } else {
            None
        };
        let Some(path) = choose(selected)? else {
            return Ok(());
        };
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("json"))
        {
            return Err(io::Error::other("请选择 JSON 文件"));
        }
        if let Some(name) = selected {
            let p = Profile::read(&self.store.path(name)?)?;
            crate::profile::create_unique(&path, &p.bytes())?;
            self.notice = "已导出选中的方案".into();
            return Ok(());
        }
        let p = Profile::read(&path)?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let base: String = stem
            .trim()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
            .take(24)
            .collect();
        let base = if base.trim().is_empty() {
            "导入方案"
        } else {
            base.trim()
        };
        for i in 0..10000 {
            let suffix = if i == 0 {
                String::new()
            } else {
                format!("-{i}")
            };
            let prefix: String = base.chars().take(24 - suffix.len()).collect();
            let name = format!("{prefix}{suffix}");
            if !self.store.path(&name)?.try_exists()? {
                self.importing = Some(p);
                self.input = name;
                self.notice.clear();
                return Ok(());
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
    fn commit_import(&mut self) -> io::Result<Profile> {
        let plan = self
            .importing
            .as_ref()
            .ok_or(io::ErrorKind::InvalidInput)?
            .clone();
        let result = self.apply_new(&self.input.clone(), &plan)?;
        self.importing = None;
        self.notice = "已导入并启用".into();
        self.show();
        Ok(result)
    }
    fn edit(&mut self, chars: impl Iterator<Item = char>, backspace: bool) {
        let limit = if self.password.is_some() { 128 } else { 24 };
        let field = self.password.as_mut().unwrap_or(&mut self.input);
        for c in chars {
            if !c.is_control() && field.chars().count() < limit {
                field.push(c);
            }
        }
        if backspace {
            field.pop();
        }
    }
    fn cancel_layer(&mut self) {
        if self.manifest.is_some() {
            if self.install.is_none() {
                self.manifest = None;
                self.notice.clear();
            }
        } else if self.official.take().is_some() || self.password.take().is_some() {
            self.notice.clear();
        } else if self.importing.take().is_some() {
            self.input.clear();
            self.notice.clear();
        } else {
            self.open = false;
        }
    }
    fn failure(&mut self, e: io::Error) {
        self.notice = match e.kind() {
            io::ErrorKind::AlreadyExists => "名称已存在，请换一个名称".into(),
            io::ErrorKind::InvalidInput => "名称无效，请使用字母、数字、汉字、空格或 - _".into(),
            io::ErrorKind::InvalidData => "配置包无效、不完整或超过 64 KiB".into(),
            io::ErrorKind::PermissionDenied => "无权读取文件或写入目录".into(),
            _ => format!("失败  {e}").chars().take(34).collect(),
        };
    }
    fn action(&mut self, i: usize, p: &Profile) -> io::Result<Option<Profile>> {
        let n = self.input.clone();
        let selected = self.names.get(self.index).cloned().unwrap_or_default();
        let mut out = None;
        if matches!(i, 6 | 7) && self.cloud.is_some() {
            self.notice = "正在处理云端请求，请稍候".into();
            return Ok(None);
        }
        match i {
            0 => out = Some(self.store.select(&selected)?),
            1 => out = Some(self.apply_new(&n, p)?),
            2 => {
                let dest = self.store.path(&n)?;
                if dest.exists() {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                let src = self.store.path(&selected)?;
                std::fs::rename(&src, &dest)?;
                if self.store.active().as_ref() == Some(&selected)
                    && let Err(e) = self.store.select(&n)
                {
                    let _ = std::fs::rename(dest, src);
                    return Err(e);
                }
            }
            3 => {
                if self.store.active().as_ref() == Some(&selected) {
                    return Err(io::Error::other("请先切换方案"));
                }
                if !self.confirm {
                    self.confirm = true;
                    self.notice = "再次点击删除确认".into();
                    return Ok(None);
                }
                std::fs::remove_file(self.store.path(&selected)?)?;
            }
            4 | 5 => {
                #[cfg(windows)]
                self.share(i == 4, picker::choose)?;
                #[cfg(not(windows))]
                {
                    let path =
                        self.store
                            .0
                            .join(if i == 4 { "export.json" } else { "import.json" });
                    self.share(i == 4, |_| Ok(Some(path)))?;
                }
                return Ok(None);
            }
            6 => {
                self.cloud = Some(job(|| crate::transfer::cloud(Action::Pull)));
                self.notice = "正在拉取…".into();
                return Ok(None);
            }
            7 => {
                if self.retry_at.is_some_and(|t| t > std::time::Instant::now()) {
                    return Ok(None);
                }
                self.password = Some(String::new());
                return Ok(None);
            }
            _ => {}
        }
        self.notice = "操作完成".into();
        self.show();
        Ok(out)
    }
    pub fn poll(&mut self, p: &Profile) {
        if !self.open
            && self.official.is_none()
            && self.manifest.is_none()
            && let Ok(m) = self.updates.try_recv()
        {
            self.manifest = m;
        }
        if self.importing.is_some() || self.password.is_some() {
            return;
        }
        if let Some(r) = &self.cloud
            && let Ok(v) = r.try_recv()
        {
            self.cloud = None;
            match v {
                ResultMsg::Version(id) => {
                    self.queued = Some(id);
                }
                ResultMsg::Apply(v) => {
                    let base = format!("Official-{:08X}", v.crc());
                    let name = (0..1000)
                        .map(|i| format!("{base}-{i}"))
                        .find(|n| self.store.path(n).is_ok_and(|p| !p.exists()))
                        .unwrap_or(base);
                    match self.apply_new(&name, &v) {
                        Ok(v) => {
                            self.pending = Some(v);
                            self.notice = "已应用官方方案".into();
                            self.show()
                        }
                        Err(_) => self.notice = "保存失败".into(),
                    }
                }
                ResultMsg::Limited(until) => {
                    self.retry_at = Some(until);
                    self.notice = "发布过于频繁".into();
                }
                ResultMsg::Rejected => {
                    self.notice = "发布未通过，请检查授权或服务器写入权限".into()
                }
                ResultMsg::Busy => self.notice = "服务器繁忙，请稍后重试".into(),
                ResultMsg::Published => self.notice = "官方方案发布成功".into(),
                ResultMsg::Failed => {
                    if self.open {
                        self.notice = "云端无响应，请检查网络后重试".into()
                    }
                }
            }
        }
        if !self.open
            && self.manifest.is_none()
            && self.official.is_none()
            && let Some(id) = self.queued.take()
            && id != p.crc()
        {
            self.official = Some(id);
        }
    }
    pub fn draw(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
        // Macroquad queues text across frames. Don't paste earlier gameplay
        // keys into a newly opened name field, or leak input behind a modal.
        if std::mem::take(&mut self.fresh_focus)
            || self.manifest.is_some()
            || self.official.is_some()
            || is_key_pressed(KeyCode::Escape)
        {
            while get_char_pressed().is_some() {}
        }
        self.hover.begin_frame();
        let out = self.frame(p, profile);
        self.hover.end_frame();
        out
    }
    fn frame(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
        draw_scrim(0.88);
        draw_rpg_panel(Rect::new(27., 18., 426., 234.), 1., None);
        if let Some(v) = self.pending.take() {
            return Some(v);
        }
        if is_key_pressed(KeyCode::Escape) && self.install.is_none() {
            self.cancel_layer();
            return None;
        }
        if let Some(m) = self.manifest.clone() {
            text(
                &format!(
                    "发现新版   {}  →  {} #{}",
                    update::badge(),
                    m.version,
                    m.build
                ),
                45.,
                38.,
            );
            let chars: Vec<char> = m.notes.chars().collect();
            let lines: Vec<_> = chars.chunks(31).collect();
            self.scroll = (self.scroll as i32 - mouse_wheel().1.clamp(-1., 1.).round() as i32)
                .clamp(0, lines.len().saturating_sub(7) as i32) as usize;
            for (i, l) in lines.iter().skip(self.scroll).take(7).enumerate() {
                text(&l.iter().collect::<String>(), 45., 66. + i as f32 * 15.);
            }
            if let Some(rx) = &self.install {
                draw_rectangle(
                    46.,
                    202.,
                    3.7 * self.progress.load(Ordering::Relaxed) as f32,
                    6.,
                    crate::menu::widgets::GOLD,
                );
                if let Ok(ok) = rx.try_recv() {
                    if ok {
                        std::process::exit(0)
                    }
                    self.install = None;
                    self.notice = "更新失败，请使用下载页或检查目录权限".into();
                }
            } else {
                text(&self.notice, 45., 180.);
                if self.btn(p, 1, 45., 213., 115., "立即更新") {
                    self.progress.store(0, Ordering::Relaxed);
                    let progress = self.progress.clone();
                    self.install = Some(job(move || update::install(m, &progress).is_ok()));
                } else if self.btn(p, 2, 177., 213., 120., "打开下载页") {
                    update::open(&m)
                } else if self.btn(p, 3, 313., 213., 115., "暂不更新") {
                    self.cancel_layer();
                }
            }
            return None;
        }
        if let Some(id) = self.official {
            text("检测到最新官方配置", 65., 67.);
            text(
                &format!("本地 {:08X}   官方 {:08X}", profile.crc(), id),
                65.,
                106.,
            );
            if self.btn(p, 1, 44., 185., 123., "前往配置中心") {
                self.show()
            } else if self.btn(p, 2, 178., 185., 120., "一键立即拉取") {
                self.show();
                let _ = self.action(6, profile);
            } else if self.btn(p, 3, 309., 185., 120., "暂不更新") {
                self.cancel_layer()
            }
            return None;
        }
        self.edit(
            std::iter::from_fn(get_char_pressed),
            is_key_pressed(KeyCode::Backspace),
        );
        if let Some(field) = &self.password {
            text("发布当前方案 · 输入授权密码", 58., 66.);
            text(&"*".repeat(field.chars().count().min(42)), 58., 108.);
            if self.btn(p, 2, 245., 170., 110., "取消") {
                self.cancel_layer()
            } else if self.btn(p, 1, 95., 170., 110., "确认发布") {
                let action = Action::Publish(profile.clone(), self.password.take().unwrap());
                self.cloud = Some(job(move || crate::transfer::cloud(action)));
                self.notice = "正在发布…".into();
            }
            return None;
        }
        if let Some(plan) = &self.importing {
            text(&format!("导入配置方案    {:08X}", plan.crc()), 58., 55.);
            text(&format!("新名称  {}_", self.input), 58., 91.);
            text("可直接修改名称，最多 24 字。确认后保存并启用。", 58., 118.);
            text(&self.notice, 58., 144.);
            if self.btn(p, 2, 245., 170., 110., "取消") {
                self.cancel_layer();
            } else if self.btn(p, 1, 95., 170., 110., "确认导入") || is_key_pressed(KeyCode::Enter)
            {
                match self.commit_import() {
                    Ok(v) => return Some(v),
                    Err(e) => self.failure(e),
                }
            }
            return None;
        }
        text(
            &format!(
                "配置中心    {:08X}    当前 {}",
                profile.crc(),
                self.store.active().unwrap_or_default()
            ),
            44.,
            30.,
        );
        let selected = self.names.get(self.index).cloned().unwrap_or_default();
        text(&format!("选中  {selected}"), 105., 62.);
        for (i, x, d) in [(30, 45., -1), (31, 381., 1)] {
            if self.btn(p, i, x, 55., 48., if d < 0 { "<" } else { ">" }) {
                self.index =
                    (self.index as i32 + d).rem_euclid(self.names.len().max(1) as i32) as usize;
                self.confirm = false;
            }
        }
        text(&format!("新名称  {}_", self.input), 45., 86.);
        for (i, label) in [
            "切换启用",
            "另存为",
            "重命名",
            "删除",
            "导出",
            "导入",
            "拉取官方",
            "发布为官方",
        ]
        .iter()
        .enumerate()
        {
            if self.btn(
                p,
                i as u64 + 1,
                45. + (i % 4) as f32 * 98.,
                108. + (i / 4) as f32 * 25.,
                91.,
                label,
            ) {
                if i != 3 {
                    self.confirm = false
                }
                match self.action(i, profile) {
                    Ok(v) => return v,
                    Err(e) => self.failure(e),
                }
            }
        }
        text("导出选中方案 · 导入完整 JSON 配置包", 45., 165.);
        text(&self.notice, 45., 190.);
        if let Some(until) = self.retry_at {
            let seconds = until
                .saturating_duration_since(std::time::Instant::now())
                .as_secs_f32()
                .ceil() as u32;
            if seconds == 0 {
                self.retry_at = None;
                if self.notice == "发布过于频繁" {
                    self.notice = "可重新发布，请再次输入授权密码".into();
                }
            } else {
                text(&format!("还需等待 {seconds} 秒才能再次发布"), 45., 216.);
            }
        }
        if self.btn(p, 20, 322., 215., 110., "返回") {
            self.cancel_layer()
        }
        None
    }
}

#[test]
fn balance_named_profiles_and_import() {
    let dir = std::env::temp_dir().join(format!("lb-ui-{}", std::process::id()));
    let store = Store(dir.clone());
    let mut p = store.startup();
    p.tuning.crossbow.set(crate::gun_settings::Field::Zoom, 2.5);
    let mut hub = offline(store);
    hub.show();
    hub.input = "A".into();
    hub.action(1, &p).unwrap();
    hub.input = "B".into();
    hub.action(2, &p).unwrap();
    assert_eq!(hub.store.active().as_deref(), Some("B"));
    let file = dir.join("中文 测试 (2).JSON");
    hub.share(true, |n| {
        assert_eq!(n, Some("B"));
        Ok(Some(file.clone()))
    })
    .unwrap();
    hub.share(false, |_| Ok(Some(file.clone()))).unwrap();
    assert_eq!(hub.input, "中文 测试 2");
    hub.input = "C".into();
    assert_eq!(hub.commit_import().unwrap().crc(), p.crc());
    assert!(hub.action(3, &p).is_err());
    hub.index = 0;
    hub.action(3, &p).unwrap();
    hub.action(3, &p).unwrap();
    assert_eq!(hub.names.len(), 2);
    assert!(hub.store.path("../other").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(test)]
fn offline(store: Store) -> Hub {
    Hub {
        pending: None,
        importing: None,
        queued: None,
        store,
        open: false,
        fresh_focus: false,
        names: vec![],
        index: 0,
        input: String::new(),
        password: None,
        notice: String::new(),
        confirm: false,
        cloud: None,
        official: None,
        retry_at: None,
        updates: mpsc::channel().1,
        manifest: None,
        install: None,
        progress: Default::default(),
        hover: Default::default(),
        scroll: 0,
    }
}

#[test]
fn navigation_alert_queue_and_focus() {
    let mut hub = offline(Store(std::path::PathBuf::new()));
    let p = Profile::legacy();
    let (tx, rx) = mpsc::channel();
    hub.updates = rx;
    let (cx, cr) = mpsc::channel();
    hub.cloud = Some(cr);
    tx.send(Some(update::Manifest {
        version: "3.0.0".into(),
        build: 3,
        protocol_version: 9,
        notes: "更新".into(),
        download_url: String::new(),
        sha256: String::new(),
    }))
    .unwrap();
    cx.send(ResultMsg::Version(p.crc() ^ 1)).unwrap();
    hub.poll(&p);
    assert!(hub.manifest.is_some() && hub.official.is_none());
    hub.cancel_layer();
    hub.poll(&p);
    assert_eq!(hub.official, Some(p.crc() ^ 1));
    hub.cancel_layer();
    assert!(!hub.blocking());
    hub.open = true;
    hub.edit("本地 方案".chars(), false);
    assert!(hub.editing_name());
    hub.action(7, &p).unwrap();
    assert!(!hub.editing_name());
    hub.edit("abcd".chars(), true);
    assert_eq!(hub.password.as_deref(), Some("abc"));
    hub.cancel_layer();
    assert!(hub.password.is_none() && hub.editing_name());
    assert_eq!(hub.input, "本地 方案");
    hub.importing = Some(p.clone());
    hub.cancel_layer();
    assert!(hub.open && hub.importing.is_none());
    hub.cancel_layer();
    assert!(!hub.blocking());
}
#[test]
fn balance_share_cancel_collision_and_failure() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("lb 共享-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let store = Store(root.join("本地 方案"));
    let p = store.startup();
    let mut hub = offline(store);
    hub.show();
    let file = root.join("Default.json");
    hub.share(true, |_| Ok(Some(file.clone()))).unwrap();
    let snapshot = || {
        fs::read_dir(root.join("本地 方案"))
            .unwrap()
            .map(|e| {
                let path = e.unwrap().path();
                (path.clone(), fs::read(path).unwrap())
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let before = snapshot();
    for export in [false, true] {
        hub.share(export, |_| Ok(None)).unwrap();
        assert!(
            hub.share(export, |_| Ok(Some(file.join("无效.json"))))
                .is_err()
        );
    }
    fs::write(&file, b"bad").unwrap();
    assert!(hub.share(true, |_| Ok(Some(file.clone()))).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"bad");
    for bad in [b"{}".to_vec(), vec![0; crate::profile::LIMIT + 1]] {
        fs::write(&file, bad).unwrap();
        assert!(hub.share(false, |_| Ok(Some(file.clone()))).is_err());
        assert!(hub.importing.is_none());
    }
    let mut custom = p.clone();
    custom.combat.max_hp = 193.;
    fs::write(&file, custom.bytes()).unwrap();
    hub.share(false, |_| Ok(Some(file.clone()))).unwrap();
    assert_eq!(hub.input, "Default-1");
    hub.input = "Default".into();
    assert!(hub.commit_import().is_err());
    assert_eq!(before, snapshot());
    hub.input = "好友 分享".into();
    let blocker = hub
        .store
        .0
        .join(format!("active.{}.pending", std::process::id()));
    fs::write(&blocker, b"owned by another writer").unwrap();
    assert!(hub.commit_import().is_err());
    assert_eq!(fs::read(&blocker).unwrap(), b"owned by another writer");
    fs::remove_file(blocker).unwrap();
    assert_eq!(before, snapshot());
    assert_eq!(hub.commit_import().unwrap().crc(), custom.crc());
    assert_eq!(hub.store.startup().crc(), custom.crc());
    assert_eq!(hub.store.active().as_deref(), Some("好友 分享"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repair_publish_retry_state() {
    let mut hub = offline(Store(std::path::PathBuf::new()));
    let p = Profile::legacy();
    let (tx, rx) = mpsc::channel();
    hub.cloud = Some(rx);
    hub.open = true;
    tx.send(ResultMsg::Limited(
        std::time::Instant::now() + std::time::Duration::from_secs(10),
    ))
    .unwrap();
    hub.poll(&p);
    hub.action(7, &p).unwrap();
    assert!(hub.password.is_none());
    hub.retry_at = Some(std::time::Instant::now());
    hub.action(7, &p).unwrap();
    assert!(hub.password.is_some());
}
