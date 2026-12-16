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
    pub store: Store,
    pub open: bool,
    names: Vec<String>,
    index: usize,
    input: String,
    password: Option<String>,
    notice: String,
    confirm: bool,
    cloud: Option<Receiver<ResultMsg>>,
    official: Option<u32>,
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
            store: Store(crate::balance::config_root().join("profiles")),
            open: false,
            names: vec![],
            index: 0,
            input: String::new(),
            password: None,
            notice: String::new(),
            confirm: false,
            cloud: Some(job(|| crate::transfer::cloud(Action::Check))),
            official: None,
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
        self.store.select(n)
    }
    fn action(&mut self, i: usize, p: &Profile) -> io::Result<Option<Profile>> {
        let n = self.input.clone();
        let selected = self.names.get(self.index).cloned().unwrap_or_default();
        let mut out = None;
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
            4 => {
                let v = Profile::read(&self.store.path(&selected)?)?;
                crate::profile::atomic(&self.store.0.join("export.json"), &v.bytes())?;
            }
            5 => {
                let v = Profile::read(&self.store.0.join("import.json"))?;
                out = Some(self.apply_new(&n, &v)?);
            }
            6 => {
                self.cloud = Some(job(|| crate::transfer::cloud(Action::Pull)));
                self.notice = "正在拉取…".into();
                return Ok(None);
            }
            7 => {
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
            && let Ok(m) = self.updates.try_recv()
        {
            self.manifest = m;
        }
        if let Some(r) = &self.cloud
            && let Ok(v) = r.try_recv()
        {
            self.cloud = None;
            match v {
                ResultMsg::Version(id) => {
                    if !self.open && id != p.crc() {
                        self.official = Some(id)
                    }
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
                ResultMsg::Published => self.notice = "官方方案发布成功".into(),
                ResultMsg::Failed => {
                    if self.open {
                        self.notice = "云端请求失败，请稍后重试".into()
                    }
                }
            }
        }
    }
    pub fn draw(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
        self.hover.begin_frame();
        let out = self.frame(p, profile);
        self.hover.end_frame();
        out
    }
    fn frame(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
        let esc = is_key_pressed(KeyCode::Escape);
        draw_scrim(0.88);
        draw_rpg_panel(Rect::new(27., 18., 426., 234.), 1., None);
        if let Some(v) = self.pending.take() {
            return Some(v);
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
                } else if esc || self.btn(p, 3, 313., 213., 115., "暂不更新") {
                    self.manifest = None;
                    self.notice.clear();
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
            } else if esc || self.btn(p, 3, 309., 185., 120., "暂不更新") {
                self.official = None
            }
            return None;
        }
        let pass = self.password.is_some();
        let field = self.password.as_mut().unwrap_or(&mut self.input);
        while let Some(c) = get_char_pressed() {
            if !c.is_control() && field.chars().count() < if pass { 128 } else { 24 } {
                field.push(c)
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            field.pop();
        }
        if pass {
            text("发布当前方案 · 输入授权密码", 58., 66.);
            text(&"*".repeat(field.chars().count().min(42)), 58., 108.);
            if esc || self.btn(p, 2, 245., 170., 110., "取消") {
                self.password = None
            } else if self.btn(p, 1, 95., 170., 110., "确认发布") {
                let action = Action::Publish(profile.clone(), self.password.take().unwrap());
                self.cloud = Some(job(move || crate::transfer::cloud(action)));
                self.notice = "正在发布…".into();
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
                    Err(e) => self.notice = format!("失败  {e}").chars().take(34).collect(),
                }
            }
        }
        text("config/profiles   import.json  /  export.json", 45., 165.);
        text(&self.notice, 45., 190.);
        if esc || self.btn(p, 20, 322., 215., 110., "返回") {
            self.open = false
        }
        None
    }
}

#[test]
fn balance_named_profiles_and_import() {
    let dir = std::env::temp_dir().join(format!("lb-ui-{}", std::process::id()));
    let store = Store(dir.clone());
    let p = store.startup();
    let mut hub = Hub {
        pending: None,
        store,
        open: false,
        names: vec![],
        index: 0,
        input: String::new(),
        password: None,
        notice: String::new(),
        confirm: false,
        cloud: None,
        official: None,
        updates: mpsc::channel().1,
        manifest: None,
        install: None,
        progress: Default::default(),
        hover: Default::default(),
        scroll: 0,
    };
    hub.show();
    hub.input = "A".into();
    hub.action(1, &p).unwrap();
    hub.input = "B".into();
    hub.action(2, &p).unwrap();
    assert_eq!(hub.store.active().as_deref(), Some("B"));
    hub.action(4, &p).unwrap();
    std::fs::rename(dir.join("export.json"), dir.join("import.json")).unwrap();
    hub.input = "C".into();
    assert_eq!(hub.action(5, &p).unwrap().unwrap().crc(), p.crc());
    assert!(hub.action(3, &p).is_err());
    hub.index = 0;
    hub.action(3, &p).unwrap();
    hub.action(3, &p).unwrap();
    assert_eq!(hub.names.len(), 2);
    assert!(hub.store.path("../other").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
