#[cfg(windows)]
mod picker;
use crate::{
    menu::widgets::{*, GOLD},
    pixel_text::{label_shadow, width as text_width},
    profile::{Profile, ProfileStats, Store},
    transfer::{Action, ResultMsg, StoreEntry, UploadMeta},
    update,
};
use macroquad::prelude::*;
use std::{
    collections::HashSet,
    io,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver},
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HubTab {
    Store,
    Local,
    Upload,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SortMode {
    Featured,
    Downloads,
    Likes,
    Newest,
}

impl SortMode {
    const ALL: [Self; 4] = [Self::Featured, Self::Downloads, Self::Likes, Self::Newest];
    fn label(self,lang:crate::localization::Language) -> &'static str {
        match self {
            Self::Featured => lang.text("Featured","综合推荐"),
            Self::Downloads => lang.text("Popular","最热下载"),
            Self::Likes => lang.text("Top rated","最多点赞"),
            Self::Newest => lang.text("Latest","最新发布"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UploadField {
    Title,
    Author,
    Desc,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PasswordPurpose {
    PublishOfficial,
    UnlockAdmin,
}

#[derive(Clone)]
struct LocalMeta {
    name: String,
    crc: u32,
    stats: ProfileStats,
}

pub struct Hub {
    pub language:crate::localization::Language,
    pending: Option<Profile>,
    importing: Option<Profile>,
    import_patch: bool,
    queued: Option<u32>,
    pub store: Store,
    pub open: bool,
    pub pending_dev: bool,
    pending_subtab: Option<usize>,
    fresh_focus: bool,
    names: Vec<String>,
    local_meta: Vec<LocalMeta>,
    index: usize,
    input: String,
    password: Option<String>,
    password_purpose: PasswordPurpose,
    admin_password: Option<String>,
    pending_admin_pass: Option<String>,
    notice: String,
    notice_tone: u8, // 0=info/ivory, 1=ok/aqua, 2=warn/gold, 3=err/coral
    confirm: bool,
    confirm_admin_delete: Option<u32>,
    cloud: Option<Receiver<ResultMsg>>,
    official: Option<u32>,
    retry_at: Option<std::time::Instant>,
    updates: Receiver<Option<update::Manifest>>,
    manifest: Option<update::Manifest>,
    install: Option<Receiver<bool>>,
    progress: Arc<AtomicUsize>,
    hover: UiHoverTracker,
    scroll: usize,
    // Workshop App-Store state
    tab: HubTab,
    sort: SortMode,
    entries: Vec<StoreEntry>,
    selected_entry: Option<u32>,
    store_scroll: usize,
    local_scroll: usize,
    liked_ids: HashSet<u32>,
    store_loaded: bool,
    // Upload form fields
    patch: bool,
    upload_title: String,
    upload_author: String,
    upload_desc: String,
    upload_field: UploadField,
}

fn job<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx
}

fn text(s: &str, x: f32, y: f32) {
    label_shadow(s, x, y, 0.68, IVORY);
}

fn text_c(s: &str, x: f32, y: f32, scale: f32, color: Color) {
    label_shadow(s, x, y, scale, color);
}

fn display_profile<'a>(name:&'a str,lang:crate::localization::Language)->&'a str{
 match name{"Valley"=>lang.text("Valley","雾汀河谷"),""=>lang.text("Active profile","当前配置"),_=>name}
}
fn clip_text(s: &str, max_w: f32, scale: f32) -> String {
    if text_width(s, scale) <= max_w {
        return s.to_owned();
    }
    let mut out = String::new();
    for ch in s.chars() {
        let mut next = out.clone();
        next.push(ch);
        next.push_str("..");
        if text_width(&next, scale) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push_str("..");
    out
}

fn wrap_lines(s: &str, max_w: f32, scale: f32, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch == '\n' {
            lines.push(std::mem::take(&mut cur));
            if lines.len() >= max_lines {
                return lines;
            }
            continue;
        }
        let mut next = cur.clone();
        next.push(ch);
        if text_width(&next, scale) > max_w && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            if lines.len() >= max_lines {
                if let Some(last) = lines.last_mut() {
                    *last = clip_text(last, max_w, scale);
                }
                return lines;
            }
            cur.push(ch);
        } else {
            cur = next;
        }
    }
    if !cur.is_empty() && lines.len() < max_lines {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push("暂无简介".into());
    }
    lines
}

fn diff_color(val: f32, base: f32) -> Color {
    if (val - base).abs() < 0.01 {
        IVORY
    } else if val > base {
        AQUA
    } else {
        CORAL
    }
}

fn fmt_num(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.1}")
    }
}

fn draw_pill(x: f32, y: f32, text_str: &str, fg: Color, bg: Color, border: Color, scale: f32) -> f32 {
    let tw = text_width(text_str, scale);
    let w = (tw + 8.0).round();
    let h = 11.0;
    draw_rectangle(x, y, w, h, bg);
    draw_hairline_rect(Rect::new(x, y, w, h), border);
    text_c(text_str, x + 4.0, y + 1.8, scale, fg);
    w
}

fn sanitize_profile_name(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(24)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        "商店方案".into()
    } else {
        trimmed.to_owned()
    }
}

fn guard_summary(v:&ProfileStats,lang:crate::localization::Language)->String{
 if v.guards==0{return lang.text("0 guards","守卫 0 人").into()}
 if lang==crate::localization::Language::English{format!("{} guard{} / {} post{} / {} path{}",v.guards,if v.guards==1{""}else{"s"},v.posts,if v.posts==1{""}else{"s"},v.paths,if v.paths==1{""}else{"s"})}
 else {format!("守卫 {} 人 · {} 驻地 {} 路线",v.guards,v.posts,v.paths)}
}
impl Hub {
    pub fn new() -> Self {
        Self {
            language:crate::localization::Language::SimplifiedChinese, pending: None,
            importing: None,
            import_patch: false,
            queued: None,
            store: Store(crate::balance::config_root().join("profiles")),
            open: false,
            pending_dev: false,
            pending_subtab: None,
            fresh_focus: false,
            names: vec![],
            local_meta: vec![],
            index: 0,
            input: String::new(),
            password: None,
            password_purpose: PasswordPurpose::PublishOfficial,
            admin_password: None,
            pending_admin_pass: None,
            notice: String::new(),
            notice_tone: 0,
            confirm: false,
            confirm_admin_delete: None,
            cloud: Some(job(|| crate::transfer::cloud(Action::Check))),
            official: None,
            retry_at: None,
            updates: job(update::check),
            manifest: None,
            install: None,
            progress: Default::default(),
            hover: Default::default(),
            scroll: 0,
            tab: HubTab::Store,
            sort: SortMode::Featured,
            entries: vec![],
            selected_entry: None,
            store_scroll: 0,
            local_scroll: 0,
            liked_ids: HashSet::new(),
            store_loaded: false,
            patch: true,
            upload_title: String::new(),
            upload_author: "玩家".into(),
            upload_desc: String::new(),
            upload_field: UploadField::Title,
        }
    }

    fn refresh_local(&mut self) {
        self.names = self.store.list();
        self.local_meta = self
            .names
            .iter()
            .filter_map(|name| {
                let path = self.store.path(name).ok()?;
                let p = Profile::read(&path).ok()?;
                Some(LocalMeta {
                    name: name.clone(),
                    crc: p.crc(),
                    stats: p.stats(),
                })
            })
            .collect();
        self.index = self
            .names
            .iter()
            .position(|n| Some(n) == self.store.active().as_ref())
            .unwrap_or(0);
    }

    fn set_notice(&mut self, msg: impl Into<String>, tone: u8) {
        self.notice = msg.into();
        self.notice_tone = tone;
    }

    fn request_store_list(&mut self) {
        if self.cloud.is_some() {
            return;
        }
        self.cloud = Some(job(|| crate::transfer::cloud(Action::WorkshopList)));
        if !self.store_loaded {
            self.set_notice("正在加载云端配置商店…", 0);
        }
    }

    pub fn take_open_dev(&mut self) -> bool {
        std::mem::take(&mut self.pending_dev)
    }

    pub fn show(&mut self) {
        let was_open = self.open;
        self.open = true;
        self.fresh_focus = true;
        self.refresh_local();
        self.input.clear();
        self.confirm = false;
        self.confirm_admin_delete = None;
        self.official = None;
        if self.upload_title.is_empty() {
            self.upload_title = self
                .store
                .active()
                .unwrap_or_else(|| "我的方案".into());
        }
        if !was_open {
            self.tab = HubTab::Store;
            self.request_store_list();
        }
    }

    #[cfg(any(windows, test))]
    pub fn editing_name(&self) -> bool {
        self.open
            && self.password.is_none()
            && self.official.is_none()
            && self.manifest.is_none()
            && (self.importing.is_some()
                || matches!(self.tab, HubTab::Local | HubTab::Upload))
    }

    pub fn blocking(&self) -> bool {
        self.open || self.manifest.is_some() || self.official.is_some()
    }

    fn btn_styled(
        &mut self,
        p: Vec2,
        i: u64,
        r: Rect,
        label: &str,
        style: ButtonStyle,
        disabled: bool,
    ) -> bool {
        rpg_button(
            r,
            label,
            style,
            disabled,
            p,
            is_mouse_button_pressed(MouseButton::Left),
            &mut self.hover,
            i,
        )
        .0
    }

    fn btn(&mut self, p: Vec2, i: u64, x: f32, y: f32, w: f32, label: &str) -> bool {
        self.btn_styled(
            p,
            i,
            Rect::new(x, y, w, 19.),
            label,
            if i == 1 {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Ghost
            },
            false,
        )
    }

    fn unique_name(&self, base_raw: &str) -> io::Result<String> {
        let base = sanitize_profile_name(base_raw);
        for i in 0..10000 {
            let suffix = if i == 0 {
                String::new()
            } else {
                format!("-{i}")
            };
            let prefix: String = base.chars().take(24 - suffix.len()).collect();
            let name = format!("{prefix}{suffix}");
            if !self.store.path(&name)?.try_exists()? {
                return Ok(name);
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    fn apply_new(&mut self, n: &str, p: &Profile) -> io::Result<Profile> {
        self.apply_mode(n, p, false)
    }
    fn apply_mode(&mut self, n: &str, p: &Profile, patch: bool) -> io::Result<Profile> {
        self.store.save_as(n, p, true, patch)?;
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
            crate::profile::create_unique(&path, &p.package(self.patch))?;
            self.set_notice("已导出选中的方案", 1);
            return Ok(());
        }
        let (p, _, patch) = Profile::read_mode(&path)?;
        self.import_patch = patch;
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
        let result = self.apply_mode(&self.input.clone(), &plan, self.import_patch)?;
        self.importing = None;
        self.set_notice("已导入并启用配置方案", 1);
        self.refresh_local();
        self.input.clear();
        Ok(result)
    }

    fn edit(&mut self, chars: impl Iterator<Item = char>, backspace: bool) {
        if let Some(field) = self.password.as_mut() {
            for c in chars {
                if !c.is_control() && field.chars().count() < 128 {
                    field.push(c);
                }
            }
            if backspace {
                field.pop();
            }
            return;
        }
        if self.importing.is_some() || self.tab == HubTab::Local {
            for c in chars {
                if !c.is_control() && self.input.chars().count() < 24 {
                    self.input.push(c);
                }
            }
            if backspace {
                self.input.pop();
            }
            return;
        }
        if self.tab == HubTab::Upload {
            let (field, limit) = match self.upload_field {
                UploadField::Title => (&mut self.upload_title, 24),
                UploadField::Author => (&mut self.upload_author, 18),
                UploadField::Desc => (&mut self.upload_desc, 80),
            };
            for c in chars {
                if !c.is_control() && field.chars().count() < limit {
                    field.push(c);
                }
            }
            if backspace {
                field.pop();
            }
        }
    }

    fn cancel_layer(&mut self) {
        if self.confirm || self.confirm_admin_delete.is_some(){self.confirm=false;self.confirm_admin_delete=None;return;}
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
        let msg: String = match e.kind() {
            io::ErrorKind::AlreadyExists => "名称已存在，请换一个名称".into(),
            io::ErrorKind::InvalidInput => "名称无效，请使用字母、数字、汉字、空格或 - _".into(),
            io::ErrorKind::InvalidData => e.to_string(),
            io::ErrorKind::PermissionDenied => "无权读取文件或写入目录".into(),
            _ => format!("失败  {e}").chars().take(34).collect(),
        };
        self.set_notice(msg, 3);
    }

    fn sorted_entries(&self) -> Vec<StoreEntry> {
        let mut list = self.entries.clone();
        match self.sort {
            SortMode::Featured => list.sort_by(|a, b| {
                b.official
                    .cmp(&a.official)
                    .then_with(|| {
                        let score_a = a.downloads.saturating_add(a.likes.saturating_mul(3));
                        let score_b = b.downloads.saturating_add(b.likes.saturating_mul(3));
                        score_b.cmp(&score_a)
                    })
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
                    .then_with(|| b.id.cmp(&a.id))
            }),
            SortMode::Downloads => list.sort_by(|a, b| {
                b.downloads
                    .cmp(&a.downloads)
                    .then_with(|| b.likes.cmp(&a.likes))
                    .then_with(|| b.id.cmp(&a.id))
            }),
            SortMode::Likes => list.sort_by(|a, b| {
                b.likes
                    .cmp(&a.likes)
                    .then_with(|| b.downloads.cmp(&a.downloads))
                    .then_with(|| b.id.cmp(&a.id))
            }),
            SortMode::Newest => list.sort_by(|a, b| {
                b.updated_at
                    .cmp(&a.updated_at)
                    .then_with(|| b.id.cmp(&a.id))
            }),
        }
        list
    }

    fn action(&mut self, i: usize, p: &Profile) -> io::Result<Option<Profile>> {
        let n = self.input.clone();
        let selected = self.names.get(self.index).cloned().unwrap_or_default();
        let mut out = None;
        if matches!(i, 6 | 7) && self.cloud.is_some() {
            self.set_notice("正在处理云端请求，请稍候", 2);
            return Ok(None);
        }
        match i {
            0 => out = Some(self.store.select(&selected)?),
            1 => out = Some(self.apply_mode(&n, p, self.patch)?),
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
                    return Err(io::Error::other("请先切换到其他方案再删除"));
                }
                if !self.confirm {
                    self.confirm = true;
                    self.set_notice("再次点击「删除」确认移除该本地配置", 2);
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
                self.set_notice("正在拉取官方配置…", 0);
                return Ok(None);
            }
            7 => {
                if self.retry_at.is_some_and(|t| t > std::time::Instant::now()) {
                    return Ok(None);
                }
                self.password_purpose = PasswordPurpose::PublishOfficial;
                self.password = Some(String::new());
                return Ok(None);
            }
            _ => {}
        }
        self.set_notice("操作完成", 1);
        self.refresh_local();
        self.input.clear();
        self.confirm = false;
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
                            self.set_notice("已下载并启用最新官方配置", 1);
                            self.refresh_local();
                        }
                        Err(_) => self.set_notice("保存官方方案失败", 3),
                    }
                }
                ResultMsg::WorkshopEntries(entries) => {
                    self.entries = entries;
                    self.store_loaded = true;
                    let sorted = self.sorted_entries();
                    if self
                        .selected_entry
                        .is_none_or(|sel| !sorted.iter().any(|e| e.id == sel))
                    {
                        self.selected_entry = sorted.first().map(|e| e.id);
                    }
                    if self.notice.contains("加载") || self.notice.contains("刷新") {
                        self.set_notice(format!("商店已同步 · 共 {} 个云端配置", self.entries.len()), 1);
                    }
                }
                ResultMsg::WorkshopUploaded { id, crc } => {
                    self.selected_entry = Some(id);
                    self.tab = HubTab::Store;
                    self.set_notice(format!("上传成功 · CRC {:08X}，已上架开源商店", crc), 1);
                    self.request_store_list();
                }
                ResultMsg::WorkshopDownloaded {
                    patch,
                    profile,
                    title,
                    apply,
                } => {
                    let name = self
                        .unique_name(&title)
                        .unwrap_or_else(|_| format!("Store-{:08X}", profile.crc()));
                    let saved = if apply {
                        self.apply_mode(&name, &profile, patch).map(Some)
                    } else {
                        self.store
                            .save_as(&name, &profile, true, patch)
                            .map(|_| None)
                    };
                    match saved {
                        Ok(Some(v)) => {
                            self.pending = Some(v);
                            self.refresh_local();
                            self.set_notice(format!("已下载并启用「{name}」"), 1);
                            self.request_store_list();
                        }
                        Ok(None) => {
                            self.refresh_local();
                            self.set_notice(format!("已保存到本地配置「{name}」"), 1);
                            self.request_store_list();
                        }
                        Err(e) => self.failure(e),
                    }
                }
                ResultMsg::WorkshopLiked { id, likes } => {
                    self.liked_ids.insert(id);
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                        entry.likes = likes;
                    }
                    self.set_notice("点赞成功", 1);
                }
                ResultMsg::AdminAuthed => {
                    if let Some(pass) = self.pending_admin_pass.take() {
                        self.admin_password = Some(pass);
                    }
                    self.set_notice("作者管理模式已解锁（可设为官方或删除配置）", 2);
                }
                ResultMsg::AdminDone(msg) => {
                    self.confirm_admin_delete = None;
                    self.set_notice(msg, 1);
                    self.request_store_list();
                }
                ResultMsg::Limited(until) => {
                    self.pending_admin_pass = None;
                    self.retry_at = Some(until);
                    self.set_notice("发布过于频繁", 2);
                }
                ResultMsg::Rejected => {
                    self.pending_admin_pass = None;
                    self.set_notice("操作未通过，请检查密码、字段格式或服务端权限", 3);
                }
                ResultMsg::Busy => {
                    self.pending_admin_pass = None;
                    self.set_notice("服务器繁忙或商店已达上限，请稍后重试", 2);
                }
                ResultMsg::Published => {
                    self.tab = HubTab::Store;
                    self.set_notice("官方配置发布成功，已同步推送给所有玩家", 1);
                    self.request_store_list();
                }
                ResultMsg::Failed => {
                    self.pending_admin_pass = None;
                    if self.open {
                        self.set_notice("云端无响应，请检查网络或服务器状态", 3);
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

    pub fn draw_lobby(&mut self,p:Vec2,profile:&Profile,menu:&mut crate::menu::MenuSystem,lang:crate::localization::Language)->Option<Profile>{
        use crate::menu::{nav,MenuPage};
        self.language=lang;
        let enabled=self.password.is_none()&&self.importing.is_none()&&self.official.is_none()&&self.manifest.is_none()&&!self.confirm&&self.confirm_admin_delete.is_none();
        crate::menu::backdrop::landscape(0,get_time()as f32);
        let change=self.draw(nav::body(p),profile);
        nav::end();
        let hit=nav::header(MenuPage::Workshop,p,lang,enabled&&is_mouse_button_pressed(MouseButton::Left));
        if let Some(sub) = self.pending_subtab.take() {
            match sub {
                1 => {
                    self.open = false;
                    menu.stack.pop();
                    menu.stack.push(MenuPage::Deployments);
                }
                2 => {
                    self.open = false;
                    menu.stack.pop();
                    menu.stack.push(MenuPage::Stats);
                }
                3 => {
                    self.open = false;
                    self.pending_dev = true;
                }
                _ => {}
            }
        } else if !self.open{menu.stack.pop();}
        else if let Some(i)=hit.filter(|&i|i!=3){
            self.open=false;
            menu.go(i);
        }
        menu.character=menu.stack.top()==Some(MenuPage::Character);
        change
    }
    pub fn draw(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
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

    fn draw_stat_grid(&self, x: f32, y: f32, w: f32, stats: &ProfileStats, base: &ProfileStats) {
        let col_w = (w - 4.0) * 0.5;
        let rows: [(&str, String, Color, &str, String, Color); 4] = [
            (
                self.language.text("HP","生命"),
                fmt_num(stats.max_hp),
                diff_color(stats.max_hp, base.max_hp),
                self.language.text("Armor","甲耐久"),
                format!("{}", stats.armor_dur),
                diff_color(stats.armor_dur as f32, base.armor_dur as f32),
            ),
            (
                self.language.text("Resist","枪减伤"),
                format!("{}/{}/{}", stats.armor_dr[0], stats.armor_dr[1], stats.armor_dr[2]),
                if stats.armor_dr == base.armor_dr { IVORY } else { GOLD },
                self.language.text("Rifle","步枪"),
                format!("{}/{:.2}s", fmt_num(stats.carbine_dmg), stats.carbine_int),
                diff_color(stats.carbine_dmg, base.carbine_dmg),
            ),
            (
                self.language.text("Sniper","狙击"),
                fmt_num(stats.sniper_dmg),
                diff_color(stats.sniper_dmg, base.sniper_dmg),
                self.language.text("Saber","军刀"),
                fmt_num(stats.saber_dmg),
                diff_color(stats.saber_dmg, base.saber_dmg),
            ),
            (
                self.language.text("Frag","手雷"),
                fmt_num(stats.frag_dmg),
                diff_color(stats.frag_dmg, base.frag_dmg),
                self.language.text("Speed","移速"),
                format!("{}/{}", fmt_num(stats.walk_speed), fmt_num(stats.run_speed)),
                diff_color(stats.run_speed, base.run_speed),
            ),
        ];
        for (idx, (k1, v1, c1, k2, v2, c2)) in rows.iter().enumerate() {
            let ry = y + idx as f32 * 16.0;
            for (ci, (k, v, col)) in [(k1, v1, *c1), (k2, v2, *c2)].into_iter().enumerate() {
                let cx = x + ci as f32 * (col_w + 4.0);
                let cell = Rect::new(cx, ry, col_w, 14.0);
                draw_rectangle(cell.x, cell.y, cell.w, cell.h, WELL_BG);
                draw_hairline_rect(cell, with_alpha(BORDER_DIM, 0.75));
                text_c(k, cx + 3.0, ry + 2.5, 0.54, MUTED);
                let vw = text_width(v, 0.56);
                text_c(v, cx + col_w - vw - 3.0, ry + 2.5, 0.56, col);
            }
        }
    }

    fn draw_store_tab(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
        let click = is_mouse_button_pressed(MouseButton::Left);
        let base_stats = profile.stats();

        // Sort & refresh toolbar (y = 42..58)
        let mut sx = 22.0;
        for (idx, mode) in SortMode::ALL.into_iter().enumerate() {
            let active = self.sort == mode;
            let bw = 54.0;
            let r = Rect::new(sx, 42.0, bw, 15.0);
            let hovered = r.contains(p);
            let bg = if active {
                with_alpha(GOLD, 0.22)
            } else if hovered {
                with_alpha(IVORY, 0.10)
            } else {
                WELL_BG
            };
            draw_rectangle(r.x, r.y, r.w, r.h, bg);
            draw_hairline_rect(r, if active { GOLD } else { BORDER_DIM });
            let tw = text_width(mode.label(self.language), 0.58);
            text_c(
                mode.label(self.language),
                r.x + (r.w - tw) * 0.5,
                r.y + 3.0,
                0.58,
                if active { GOLD } else { IVORY },
            );
            if hovered && click {
                self.sort = mode;
                self.store_scroll = 0;
            }
            sx += bw + 4.0;
            let _ = idx;
        }

        let count_lbl = format!("{} {}",self.entries.len(),self.language.text("items","个"));
        text_c(&count_lbl, 344.0, 45.0, 0.58, MUTED);
        if self.btn_styled(
            p,
            101,
            Rect::new(398.0, 41.0, 60.0, 17.0),
            if self.cloud.is_some() { self.language.text("Syncing","同步中") } else { self.language.text("Refresh","刷新商店") },
            ButtonStyle::Ghost,
            self.cloud.is_some(),
        ) {
            self.set_notice("正在刷新云端商店…", 0);
            self.request_store_list();
        }

        // Left list + Right inspector
        let list_rect = Rect::new(22.0, 62.0, 250.0, 172.0);
        let detail_rect = Rect::new(278.0, 62.0, 180.0, 172.0);

        draw_flat_panel(list_rect, SURFACE_0, BORDER_SUBTLE);
        draw_flat_panel(detail_rect, SURFACE_1, BORDER_SUBTLE);

        let sorted = self.sorted_entries();
        let visible_cards = 4usize;
        if list_rect.contains(p) {
            let wheel = mouse_wheel().1;
            if wheel.abs() > 0.01 {
                let max_s = sorted.len().saturating_sub(visible_cards) as i32;
                self.store_scroll =
                    (self.store_scroll as i32 - wheel.signum() as i32).clamp(0, max_s) as usize;
            }
        }
        let max_scroll = sorted.len().saturating_sub(visible_cards);
        self.store_scroll = self.store_scroll.min(max_scroll);

        if sorted.is_empty() {
            let empty_msg = if self.cloud.is_some() {
                self.language.text("Connecting to Workshop...","正在连接云端配置商店…")
            } else {
                self.language.text("No profiles yet","云端商店还没有玩家配置")
            };
            let mw = text_width(empty_msg, 0.66);
            text_c(
                empty_msg,
                list_rect.x + (list_rect.w - mw) * 0.5,
                list_rect.y + 58.0,
                0.66,
                MUTED,
            );
            text_c(
                self.language.text("Share the first profile","成为第一个分享玩法配置的作者吧！"),
                list_rect.x + 42.0,
                list_rect.y + 78.0,
                0.58,
                with_alpha(IVORY, 0.72),
            );
            if self.btn_styled(
                p,
                102,
                Rect::new(list_rect.x + 65.0, list_rect.y + 104.0, 120.0, 20.0),
                self.language.text("Upload mine","去上传我的配置"),
                ButtonStyle::Primary,
                false,
            ) {
                self.tab = HubTab::Upload;
                self.fresh_focus = true;
            }
        } else {
            let card_w = if sorted.len() > visible_cards {
                list_rect.w - 14.0
            } else {
                list_rect.w - 8.0
            };
            let card_h = 39.0;
            let gap = 3.5;
            for (slot, entry) in sorted
                .iter()
                .skip(self.store_scroll)
                .take(visible_cards)
                .enumerate()
            {
                let cy = list_rect.y + 4.0 + slot as f32 * (card_h + gap);
                let card = Rect::new(list_rect.x + 4.0, cy, card_w, card_h);
                let is_sel = self.selected_entry == Some(entry.id);
                let hovered = card.contains(p);

                let fill = if is_sel {
                    SURFACE_HOVER
                } else if hovered {
                    lerp_color(SURFACE_2, SURFACE_HOVER, 0.65)
                } else {
                    SURFACE_2
                };
                let border = if is_sel || entry.official {
                    ACCENT_GOLD
                } else if hovered {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                };
                draw_flat_panel(card, fill, border);
                // Left accent stripe (gold for official / selected only; no decorative cyan bars)
                if entry.official || is_sel {
                    draw_rectangle(card.x + 1.0, card.y + 2.0, 2.0, card.h - 4.0, ACCENT_GOLD);
                }

                // Row 1: Badge + Title + Metrics
                let badge_w = if entry.official {
                    draw_pill(
                        card.x + 6.0,
                        card.y + 3.0,
                        self.language.text("Official","官方"),
                        ACCENT_GOLD,
                        with_alpha(ACCENT_GOLD, 0.14),
                        with_alpha(ACCENT_GOLD, 0.65),
                        0.52,
                    )
                } else {
                    draw_pill(
                        card.x + 6.0,
                        card.y + 3.0,
                        self.language.text("User","社区"),
                        TEXT_SECONDARY,
                        SURFACE_0,
                        BORDER_SUBTLE,
                        0.52,
                    )
                };
                let metrics = format!("{}{}  {}{}",self.language.text("DL ","下"),entry.downloads,self.language.text("+","赞"),entry.likes);
                let mw = text_width(&metrics, 0.54);
                let title_x = card.x + 6.0 + badge_w + 4.0;
                let title_max = (card.right() - mw - 6.0 - title_x).max(40.0);
                text_c(
                    &clip_text(&entry.title, title_max, 0.64),
                    title_x,
                    card.y + 3.0,
                    0.64,
                    if entry.official { ACCENT_GOLD } else { TEXT_PRIMARY },
                );
                text_c(
                    &metrics,
                    card.right() - mw - 5.0,
                    card.y + 4.0,
                    0.54,
                    TEXT_MUTED,
                );

                // Row 2: Author + Guard summary (CRC32 & schema version moved to right detail footer!)
                let compat_note = if entry.schema > crate::profile::CURRENT_SCHEMA {
                    self.language.text("Update required","需更新客户端")
                } else {
                    &entry.author
                };
                let meta_line = format!(
                    "{} · {}",
                    compat_note,
                    guard_summary(&entry.stats, self.language),
                );
                text_c(
                    &clip_text(&meta_line, card.w - 58.0, 0.54),
                    card.x + 7.0,
                    card.y + 16.0,
                    0.54,
                    TEXT_SECONDARY,
                );
                if entry.crc == profile.crc() {
                    let aw = text_width(self.language.text("Active","当前使用"), 0.50) + 8.0;
                    draw_pill(
                        card.right() - aw - 5.0,
                        card.y + 15.0,
                        self.language.text("Active","当前使用"),
                        ACCENT_GOLD,
                        with_alpha(ACCENT_GOLD, 0.14),
                        with_alpha(ACCENT_GOLD, 0.65),
                        0.50,
                    );
                }

                // Row 3: Quick flavor stats strip
                let s = &entry.stats;
                let quick = if self.language==crate::localization::Language::SimplifiedChinese{format!("生命 {}   防御 {}/{}/{}   步枪 {}   狙击 {}   军刀 {}   移速 {}",fmt_num(s.max_hp),s.armor_dr[0],s.armor_dr[1],s.armor_dr[2],fmt_num(s.carbine_dmg),fmt_num(s.sniper_dmg),fmt_num(s.saber_dmg),fmt_num(s.run_speed))}else{format!(
                    "HP {}   DEF {}/{}/{}   R {}   S {}   K {}   V {}",
                    fmt_num(s.max_hp),
                    s.armor_dr[0],
                    s.armor_dr[1],
                    s.armor_dr[2],
                    fmt_num(s.carbine_dmg),
                    fmt_num(s.sniper_dmg),
                    fmt_num(s.saber_dmg),
                    fmt_num(s.run_speed),
                )};
                text_c(
                    &clip_text(&quick, card.w - 14.0, 0.52),
                    card.x + 7.0,
                    card.y + 27.5,
                    0.52,
                    with_alpha(IVORY, 0.78),
                );

                if hovered && click {
                    self.selected_entry = Some(entry.id);
                    self.confirm_admin_delete = None;
                }
            }

            // Scrollbar track & thumb
            if sorted.len() > visible_cards {
                rpg_scrollbar(
                    Rect::new(list_rect.right() - 7.0, list_rect.y + 4.0, 4.0, list_rect.h - 8.0),
                    self.store_scroll,
                    visible_cards,
                    sorted.len(),
                );
            }
        }

        // Right Inspector Panel
        let selected = self
            .selected_entry
            .and_then(|id| sorted.iter().find(|e| e.id == id))
            .or_else(|| sorted.first())
            .cloned();

        if let Some(entry) = selected {
            self.selected_entry = Some(entry.id);
            let ix = detail_rect.x + 7.0;
            let iw = detail_rect.w - 14.0;

            text_c(
                &clip_text(&entry.title, iw - 34.0, 0.70),
                ix,
                detail_rect.y + 6.0,
                0.70,
                if entry.official { GOLD } else { IVORY },
            );
            if entry.official {
                draw_pill(
                    detail_rect.right() - 32.0,
                    detail_rect.y + 6.0,
                    self.language.text("Official","官方"),
                    GOLD,
                    with_alpha(GOLD, 0.2),
                    GOLD,
                    0.52,
                );
            }
            text_c(
                &format!(
                    "{} · {}",
                    entry.author,
                    guard_summary(&entry.stats, self.language)
                ),
                ix,
                detail_rect.y + 19.5,
                0.54,
                TEXT_SECONDARY,
            );

            // Description well
            let desc_box = Rect::new(ix, detail_rect.y + 29.0, iw, 25.0);
            draw_flat_panel(desc_box, SURFACE_0, BORDER_SUBTLE);
            for (li, line) in wrap_lines(&entry.desc, iw - 8.0, 0.54, 2).iter().enumerate() {
                text_c(line, ix + 4.0, desc_box.y + 2.0 + li as f32 * 10.5, 0.54, TEXT_PRIMARY);
            }

            // Core stats comparison grid
            self.draw_stat_grid(ix, detail_rect.y + 57.0, iw, &entry.stats, &base_stats);

            let busy = self.cloud.is_some();
            let y_cta = detail_rect.y + 122.0;

            if self.btn_styled(
                p,
                110,
                Rect::new(ix, y_cta, iw, 17.0),
                self.language.text("Download and use","下载并立即启用"),
                ButtonStyle::Hero,
                busy,
            ) {
                if entry.schema > crate::profile::CURRENT_SCHEMA {
                    self.set_notice("该配置需要更高版本游戏才可使用", 3);
                    return None;
                }
                let id = entry.id;
                let title = entry.title.clone();
                self.cloud = Some(job(move || {
                    crate::transfer::cloud(Action::WorkshopDownload {
                        entry_id: id,
                        title,
                        apply: true,
                    })
                }));
                self.set_notice("正在下载并部署配置…", 0);
            }

            let half = (iw - 4.0) * 0.5;
            let y_row2 = y_cta + 19.0;
            if self.btn_styled(
                p,
                111,
                Rect::new(ix, y_row2, half, 16.0),
                self.language.text("Save locally","仅保存本地"),
                ButtonStyle::Ghost,
                busy,
            ) {
                if entry.schema > crate::profile::CURRENT_SCHEMA {
                    self.set_notice("该配置需要更高版本游戏才可使用", 3);
                    return None;
                }
                let id = entry.id;
                let title = entry.title.clone();
                self.cloud = Some(job(move || {
                    crate::transfer::cloud(Action::WorkshopDownload {
                        entry_id: id,
                        title,
                        apply: false,
                    })
                }));
                self.set_notice("正在下载到本地配置库…", 0);
            }
            let liked = self.liked_ids.contains(&entry.id);
            let like_lbl = if liked {
                format!("{} {}",self.language.text("Liked","已赞"),entry.likes)
            } else {
                format!("{} {}",self.language.text("Like","点赞"),entry.likes)
            };
            if self.btn_styled(
                p,
                112,
                Rect::new(ix + half + 4.0, y_row2, half, 16.0),
                &like_lbl,
                ButtonStyle::Ghost,
                busy || liked,
            ) {
                let id = entry.id;
                self.cloud = Some(job(move || crate::transfer::cloud(Action::WorkshopLike(id))));
            }

            // Detail footer: CRC32 & schema version live here instead of cluttering list cards.
            let footer_meta = format!(
                "CRC32 {:08X} · {} · {} · s{}",
                entry.crc,
                if entry.is_patch {
                    self.language.text("Patch", "补丁")
                } else {
                    self.language.text("Full", "完整")
                },
                if entry.game_version.is_empty() {
                    "-"
                } else {
                    entry.game_version.as_str()
                },
                entry.schema
            );
            text_c(
                &clip_text(&footer_meta, iw, 0.48),
                ix,
                detail_rect.y + 160.5,
                0.48,
                TEXT_MUTED,
            );

            // Author Admin Bar (shown right in header/bottom when unlocked)
            if let Some(admin_pass) = self.admin_password.clone() {
                let y_adm = detail_rect.bottom() - 18.0;
                // Re-place compactly if needed: shift y_cta up slightly when admin is active
                let _ = y_adm;
                let admin_bar = Rect::new(22.0, 236.0, 436.0, 18.0);
                draw_rectangle(admin_bar.x, admin_bar.y, admin_bar.w, admin_bar.h, color_u8!(38, 28, 16, 235));
                draw_hairline_rect(admin_bar, with_alpha(GOLD, 0.75));
                text_c(
                    &format!("作者管理 · 选中「{}」", clip_text(&entry.title, 150.0, 0.56)),
                    admin_bar.x + 6.0,
                    admin_bar.y + 4.0,
                    0.56,
                    GOLD,
                );
                if self.btn_styled(
                    p,
                    120,
                    Rect::new(admin_bar.right() - 156.0, admin_bar.y + 1.5, 76.0, 15.0),
                    if entry.official { self.language.text("Official","已是官方") } else { self.language.text("Promote","设为官方") },
                    ButtonStyle::Primary,
                    busy || entry.official,
                ) {
                    let id = entry.id;
                    let pass = admin_pass.clone();
                    self.cloud = Some(job(move || {
                        crate::transfer::cloud(Action::AdminSetOfficial {
                            entry_id: id,
                            password: pass,
                        })
                    }));
                    self.set_notice("正在设为官方配置…", 2);
                }
                let confirming = self.confirm_admin_delete == Some(entry.id);
                if self.btn_styled(
                    p,
                    121,
                    Rect::new(admin_bar.right() - 76.0, admin_bar.y + 1.5, 72.0, 15.0),
                    if confirming { self.language.text("Confirm","确认删除") } else { self.language.text("Delete","删除配置") },
                    ButtonStyle::Danger,
                    busy,
                ) {
                    if !confirming {
                        self.confirm_admin_delete = Some(entry.id);
                        self.set_notice("再次点击「确认删除」从云端移除该配置", 2);
                    } else {
                        let id = entry.id;
                        let pass = admin_pass;
                        self.cloud = Some(job(move || {
                            crate::transfer::cloud(Action::AdminDelete {
                                entry_id: id,
                                password: pass,
                            })
                        }));
                        self.set_notice("正在删除云端配置…", 2);
                    }
                }
            }
        } else {
            let msg = self.language.text("Select a profile","选择左侧配置查看详细数值");
            let mw = text_width(msg, 0.58);
            text_c(
                msg,
                detail_rect.x + (detail_rect.w - mw) * 0.5,
                detail_rect.y + 78.0,
                0.58,
                MUTED,
            );
        }

        None
    }

    fn draw_local_tab(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
        let click = is_mouse_button_pressed(MouseButton::Left);
        let active_name = self.store.active().unwrap_or_default();
        let base_stats = profile.stats();

        let list_rect = Rect::new(22.0, 44.0, 212.0, 190.0);
        let panel_rect = Rect::new(240.0, 44.0, 218.0, 190.0);
        draw_flat_panel(list_rect, SURFACE_0, BORDER_SUBTLE);
        draw_flat_panel(panel_rect, SURFACE_1, BORDER_SUBTLE);

        let visible = 5usize;
        if list_rect.contains(p) {
            let wheel = mouse_wheel().1;
            if wheel.abs() > 0.01 {
                let max_s = self.local_meta.len().saturating_sub(visible) as i32;
                self.local_scroll =
                    (self.local_scroll as i32 - wheel.signum() as i32).clamp(0, max_s) as usize;
            }
        }
        let max_s = self.local_meta.len().saturating_sub(visible);
        self.local_scroll = self.local_scroll.min(max_s);

        let card_h = 34.0;
        let gap = 3.0;
        let card_w = list_rect.w - 10.0;
        for (slot, meta) in self
            .local_meta
            .iter()
            .skip(self.local_scroll)
            .take(visible)
            .enumerate()
        {
            let real_idx = self.local_scroll + slot;
            let cy = list_rect.y + 4.0 + slot as f32 * (card_h + gap);
            let card = Rect::new(list_rect.x + 4.0, cy, card_w, card_h);
            let is_sel = self.index == real_idx;
            let is_act = meta.name == active_name;
            let hovered = card.contains(p);

            draw_flat_panel(
                card,
                if is_sel {
                    SURFACE_HOVER
                } else if hovered {
                    lerp_color(SURFACE_2, SURFACE_HOVER, 0.65)
                } else {
                    SURFACE_2
                },
                if is_sel || is_act {
                    ACCENT_GOLD
                } else if hovered {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                },
            );
            if is_act || is_sel {
                draw_rectangle(card.x + 1.0, card.y + 2.0, 2.0, card.h - 4.0, ACCENT_GOLD);
            }
            text_c(
                &clip_text(display_profile(&meta.name,self.language), card.w - 58.0, 0.64),
                card.x + 7.0,
                card.y + 4.0,
                0.64,
                if is_act { ACCENT_GOLD } else { TEXT_PRIMARY },
            );
            if is_act {
                draw_pill(
                    card.right() - 42.0,
                    card.y + 4.0,
                    self.language.text("Active","当前生效"),
                    ACCENT_GOLD,
                    with_alpha(ACCENT_GOLD, 0.14),
                    with_alpha(ACCENT_GOLD, 0.65),
                    0.50,
                );
            }
            text_c(
                &clip_text(&guard_summary(&meta.stats, self.language), card.w - 14.0, 0.52),
                card.x + 7.0,
                card.y + 18.5,
                0.52,
                TEXT_SECONDARY,
            );
            if hovered && click {
                self.index = real_idx;
                self.confirm = false;
            }
        }

        // Right local management panel
        let ix = panel_rect.x + 8.0;
        let iw = panel_rect.w - 16.0;
        let selected_meta = self.local_meta.get(self.index).cloned();
        let sel_name = selected_meta
            .as_ref()
            .map(|m| m.name.as_str())
            .unwrap_or(self.language.text("None","无"));

        text_c(
            &format!("{}  {}",self.language.text("Profile","选中方案"), clip_text(display_profile(sel_name,self.language), iw - 54.0, 0.66)),
            ix,
            panel_rect.y + 7.0,
            0.66,
            GOLD,
        );
        if let Some(meta) = &selected_meta {
            let crc_txt = format!("CRC32 {:08X}", meta.crc);
            text_c(
                &crc_txt,
                panel_rect.right() - text_width(&crc_txt, 0.50) - 8.0,
                panel_rect.y + 8.5,
                0.50,
                TEXT_MUTED,
            );
            self.draw_stat_grid(ix, panel_rect.y + 23.0, iw, &meta.stats, &base_stats);
        }

        // Name input field
        let box_y = panel_rect.y + 92.0;
        text_c(self.language.text("New name for copy or rename","新名称（另存为 / 重命名）"), ix, box_y, 0.54, MUTED);
        let input_r = Rect::new(ix, box_y + 11.0, iw, 18.0);
        draw_rectangle(input_r.x, input_r.y, input_r.w, input_r.h, WELL_BG);
        draw_hairline_rect(input_r, with_alpha(GOLD, 0.65));
        let shown = if self.input.is_empty() {
            self.language.text("Type name...","直接键盘输入名称…").to_owned()
        } else {
            format!("{}_", self.input)
        };
        text_c(
            &clip_text(&shown, iw - 10.0, 0.60),
            input_r.x + 5.0,
            input_r.y + 3.5,
            0.60,
            if self.input.is_empty() { MUTED } else { IVORY },
        );

        let third = (iw - 8.0) / 3.0;
        let row1_y = box_y + 34.0;
        let row2_y = row1_y + 21.0;
        let row3_y = row2_y + 21.0;

        for (col, (act_i, lbl, style)) in [
            (0usize, self.language.text("Use","切换启用"), ButtonStyle::Primary),
            (1, self.language.text("Save as","另存为"), ButtonStyle::Ghost),
            (2, self.language.text("Rename","重命名"), ButtonStyle::Ghost),
        ]
        .into_iter()
        .enumerate()
        {
            if self.btn_styled(
                p,
                200 + act_i as u64,
                Rect::new(ix + col as f32 * (third + 4.0), row1_y, third, 18.0),
                lbl,
                style,
                false,
            ) {
                self.confirm = false;
                match self.action(act_i, profile) {
                    Ok(v) => return v,
                    Err(e) => self.failure(e),
                }
            }
        }

        for (col, (act_i, lbl, style)) in [
            (4usize, self.language.text("Export","导出JSON"), ButtonStyle::Ghost),
            (5, self.language.text("Import","导入JSON"), ButtonStyle::Ghost),
            (
                3,
                if self.confirm { self.language.text("Confirm","确认删除") } else { self.language.text("Delete","删除") },
                ButtonStyle::Danger,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if self.btn_styled(
                p,
                210 + act_i as u64,
                Rect::new(ix + col as f32 * (third + 4.0), row2_y, third, 18.0),
                lbl,
                style,
                false,
            ) {
                if act_i != 3 {
                    self.confirm = false;
                }
                match self.action(act_i, profile) {
                    Ok(v) => return v,
                    Err(e) => self.failure(e),
                }
            }
        }

        self.mode_button(p, Rect::new(ix + iw * 0.37, row3_y, iw * 0.63, 18.));
        if self.btn_styled(
            p,
            220,
            Rect::new(ix, row3_y, iw * 0.36, 18.0),
            self.language.text("Share","上传分享"),
            ButtonStyle::Ghost,
            false,
        ) {
            self.upload_title = self
                .store
                .active()
                .unwrap_or_else(|| "我的方案".into());
            self.tab = HubTab::Upload;
            self.fresh_focus = true;
        }
        None
    }

    fn mode_button(&mut self, p: Vec2, r: Rect) {
        if self.btn_styled(
            p,
            799,
            r,
            if self.patch {
                self.language.text("Patch (default)","差异补丁包（推荐）")
            } else {
                self.language.text("Snapshot","完整快照包")
            },
            ButtonStyle::Ghost,
            false,
        ) {
            self.patch = !self.patch;
        }
    }
    fn draw_upload_tab(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
        let click = is_mouse_button_pressed(MouseButton::Left);
        let form_rect = Rect::new(22.0, 44.0, 250.0, 190.0);
        let prev_rect = Rect::new(278.0, 44.0, 180.0, 190.0);
        draw_flat_panel(form_rect, SURFACE_1, BORDER_SUBTLE);
        draw_flat_panel(prev_rect, SURFACE_1, BORDER_SUBTLE);

        let fx = form_rect.x + 10.0;
        let fw = form_rect.w - 20.0;
        text_c(self.language.text("Share a profile","分享配置到开源商店"), fx, form_rect.y + 8.0, 0.72, GOLD);
        text_c(
            self.language.text("Select a field to edit","点击输入框切换编辑 · 所有玩家均可免费上传与下载"),
            fx,
            form_rect.y + 23.0,
            0.54,
            MUTED,
        );

        let fields: [(UploadField, &str, &str, f32, f32); 3] = [
            (UploadField::Title, self.language.text("Title (24)","配置标题（最多24字）"), &self.upload_title.clone(), 40.0, 18.0),
            (UploadField::Author, self.language.text("Author (18)","作者昵称（最多18字）"), &self.upload_author.clone(), 76.0, 18.0),
            (UploadField::Desc, self.language.text("Description (80)","玩法简介（最多80字）"), &self.upload_desc.clone(), 112.0, 32.0),
        ];
        for (kind, lbl, val, dy, h) in fields {
            let focused = self.upload_field == kind;
            text_c(lbl, fx, form_rect.y + dy, 0.54, if focused { GOLD } else { MUTED });
            let r = Rect::new(fx, form_rect.y + dy + 11.0, fw, h);
            draw_rectangle(r.x, r.y, r.w, r.h, WELL_BG);
            draw_hairline_rect(r, if focused { GOLD } else { BORDER_DIM });
            if r.contains(p) && click {
                self.upload_field = kind;
            }
            let display = if focused {
                format!("{val}_")
            } else if val.is_empty() {
                self.language.text("Click to edit","点击填写…").into()
            } else {
                val.to_owned()
            };
            let color = if val.is_empty() && !focused { MUTED } else { IVORY };
            if h > 22.0 {
                for (li, line) in wrap_lines(&display, fw - 10.0, 0.58, 2).iter().enumerate() {
                    text_c(line, r.x + 5.0, r.y + 3.5 + li as f32 * 12.5, 0.58, color);
                }
            } else {
                text_c(&clip_text(&display, fw - 10.0, 0.60), r.x + 5.0, r.y + 3.5, 0.60, color);
            }
        }

        let busy = self.cloud.is_some();
        let half = (fw - 6.0) * 0.5;
        let btn_y = form_rect.bottom() - 25.0;
        if self.btn_styled(
            p,
            301,
            Rect::new(fx, btn_y, half, 19.0),
            self.language.text("Upload","上传到开源商店"),
            ButtonStyle::Primary,
            busy,
        ) {
            if self.upload_title.trim().is_empty() {
                self.set_notice("请先填写配置标题", 2);
            } else if self.retry_at.is_some_and(|t| t > std::time::Instant::now()) {
                self.set_notice("上传过于频繁，请稍候再试", 2);
            } else {
                let meta = UploadMeta {
                    is_patch: self.patch,
                    title: self.upload_title.clone(),
                    author: self.upload_author.clone(),
                    desc: self.upload_desc.clone(),
                };
                let prof = profile.clone();
                self.cloud = Some(job(move || {
                    crate::transfer::cloud(Action::WorkshopUpload(prof, meta))
                }));
                self.set_notice("正在上传到开源商店…", 0);
            }
        }
        if self.btn_styled(
            p,
            302,
            Rect::new(fx + half + 6.0, btn_y, half, 19.0),
            self.language.text("Publish official","发布为官方配置"),
            ButtonStyle::Ghost,
            busy,
        ) {
            if self.retry_at.is_some_and(|t| t > std::time::Instant::now()) {
                self.set_notice("发布过于频繁，请稍候再试", 2);
            } else if let Some(pass) = self.admin_password.clone() {
                let meta = UploadMeta {
                    is_patch: false,
                    title: if self.upload_title.trim().is_empty() {
                        format!("官方方案 {:08X}", profile.crc())
                    } else {
                        self.upload_title.clone()
                    },
                    author: if self.upload_author.trim().is_empty() {
                        self.language.text("Official","官方").into()
                    } else {
                        self.upload_author.clone()
                    },
                    desc: self.upload_desc.clone(),
                };
                let prof = profile.clone();
                self.cloud = Some(job(move || {
                    crate::transfer::cloud(Action::PublishWithMeta(prof, pass, meta))
                }));
                self.set_notice("正在发布官方配置…", 2);
            } else {
                self.password_purpose = PasswordPurpose::PublishOfficial;
                self.password = Some(String::new());
            }
        }

        // Right live card preview
        let px = prev_rect.x + 8.0;
        let pw = prev_rect.w - 16.0;
        let stats = profile.stats();
        text_c(self.language.text("Preview","商店卡片实时预览"), px, prev_rect.y + 8.0, 0.64, AQUA);
        text_c(
            &format!(
                "当前生效: {}",
                clip_text(display_profile(&self.store.active().unwrap_or_default(),self.language), pw - 48.0, 0.56)
            ),
            px,
            prev_rect.y + 24.0,
            0.56,
            IVORY,
        );
        text_c(
            &format!("CRC32 校验号: {:08X}", profile.crc()),
            px,
            prev_rect.y + 37.0,
            0.56,
            GOLD,
        );
        self.draw_stat_grid(px, prev_rect.y + 54.0, pw, &stats, &stats);
        self.mode_button(p, Rect::new(px, prev_rect.y + 125., pw, 18.));
        text_c(
            if self.patch {
                self.language.text("Patch / new defaults","仅改动项 · 新枪随版本更新")
            } else {
                self.language.text("Snapshot / fixed values","完整快照 · 锁定全部数值")
            },
            px,
            prev_rect.y + 152.,
            0.53,
            MUTED,
        );
        None
    }

    fn frame(&mut self, p: Vec2, profile: &Profile) -> Option<Profile> {
        draw_scrim(if crate::menu::nav::full_page(){0.65}else{0.88});
        if let Some(v) = self.pending.take() {
            return Some(v);
        }
        if is_key_pressed(KeyCode::Escape) && self.install.is_none() {
            self.cancel_layer();
            return None;
        }

        // 1. Auto-update manifest modal
        if let Some(m) = self.manifest.clone() {
            draw_rpg_panel(Rect::new(27., 18., 426., 234.), 1., None);
            text(
                &format!(
                    "发现新版   {}  ->  {} #{}",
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
                    GOLD,
                );
                if let Ok(ok) = rx.try_recv() {
                    if ok {
                        std::process::exit(0)
                    }
                    self.install = None;
                    self.set_notice("更新失败，请使用下载页或检查目录权限", 3);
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

        // 2. Startup official config diff modal
        if let Some(id) = self.official {
            draw_rpg_panel(Rect::new(56., 48., 368., 174.), 1., None);
            text_c("检测到最新官方配置", 76., 68., 0.85, GOLD);
            text_c(
                &format!("本地校验号 {:08X}   ->   官方最新 {:08X}", profile.crc(), id),
                76.,
                104.,
                0.66,
                IVORY,
            );
            text_c(
                "可在配置商店预览差异后下载，或直接一键拉取并启用。",
                76.,
                128.,
                0.58,
                MUTED,
            );
            if self.btn(p, 1, 70., 174., 110., "前往配置中心") {
                self.show()
            } else if self.btn(p, 2, 186., 174., 110., "一键立即拉取") {
                self.show();
                let _ = self.action(6, profile);
            } else if self.btn(p, 3, 302., 174., 102., "暂不更新") {
                self.cancel_layer()
            }
            return None;
        }

        self.edit(
            std::iter::from_fn(get_char_pressed),
            is_key_pressed(KeyCode::Backspace),
        );

        // 3. Password prompt modal (Publish Official or Unlock Admin Mode)
        if let Some(field) = &self.password {
            draw_rpg_panel(Rect::new(76., 54., 328., 162.), 1., None);
            let is_admin = self.password_purpose == PasswordPurpose::UnlockAdmin;
            text_c(
                if is_admin {
                    "解锁作者管理模式 · 输入管理密码"
                } else {
                    "发布官方配置 · 输入授权密码"
                },
                96.,
                74.,
                0.76,
                GOLD,
            );
            let pw_box = Rect::new(96., 106., 288., 22.);
            draw_rectangle(pw_box.x, pw_box.y, pw_box.w, pw_box.h, WELL_BG);
            draw_hairline_rect(pw_box, GOLD);
            text_c(
                &format!("{}_", "*".repeat(field.chars().count().min(36))),
                pw_box.x + 8.,
                pw_box.y + 5.,
                0.70,
                IVORY,
            );
            text_c(
                "口令经 HMAC-SHA256 挑战签名验证，不通过网络明文传输。",
                96.,
                136.,
                0.54,
                MUTED,
            );
            if self.btn(p, 2, 250., 174., 110., self.language.text("Cancel","取消")) {
                self.cancel_layer()
            } else if self.btn(
                p,
                1,
                118.,
                174.,
                116.,
                if is_admin { "确认解锁" } else { "确认发布" },
            ) || is_key_pressed(KeyCode::Enter)
            {
                let pass = self.password.take().unwrap();
                if is_admin {
                    self.pending_admin_pass = Some(pass.clone());
                    self.cloud = Some(job(move || crate::transfer::cloud(Action::AdminAuth(pass))));
                    self.set_notice("正在验证作者管理权限…", 0);
                } else {
                    let meta = UploadMeta {
                        is_patch: false,
                        title: if self.upload_title.trim().is_empty() {
                            format!("官方方案 {:08X}", profile.crc())
                        } else {
                            self.upload_title.clone()
                        },
                        author: if self.upload_author.trim().is_empty() {
                            self.language.text("Official","官方").into()
                        } else {
                            self.upload_author.clone()
                        },
                        desc: self.upload_desc.clone(),
                    };
                    let prof = profile.clone();
                    self.cloud = Some(job(move || {
                        crate::transfer::cloud(Action::PublishWithMeta(prof, pass, meta))
                    }));
                    self.set_notice("正在发布官方配置…", 2);
                }
            }
            return None;
        }

        // 4. Local JSON Import confirmation modal
        if let Some(plan) = &self.importing {
            draw_rpg_panel(Rect::new(56., 44., 368., 182.), 1., None);
            text_c(&format!("导入配置方案    {:08X}", plan.crc()), 76., 62., 0.78, GOLD);
            let box_r = Rect::new(76., 88., 328., 22.);
            draw_rectangle(box_r.x, box_r.y, box_r.w, box_r.h, WELL_BG);
            draw_hairline_rect(box_r, GOLD);
            text_c(&format!("{}_", self.input), box_r.x + 8., box_r.y + 5., 0.68, IVORY);
            text_c("可直接修改名称，最多 24 字。确认后保存并启用。", 76., 118., 0.58, MUTED);
            text_c(&self.notice, 76., 142., 0.60, CORAL);
            if self.btn(p, 2, 250., 180., 110., self.language.text("Cancel","取消")) {
                self.cancel_layer();
            } else if self.btn(p, 1, 118., 180., 116., self.language.text("Import","确认导入")) || is_key_pressed(KeyCode::Enter)
            {
                match self.commit_import() {
                    Ok(v) => return Some(v),
                    Err(e) => self.failure(e),
                }
            }
            return None;
        }

        // 5. Main App-Store Workshop Window
        let full = crate::menu::nav::full_page();
        let outer = Rect::new(12., 8., 456., 254.);
        if !full {
            draw_rpg_panel(outer, 1., None);
        }

        let click = is_mouse_button_pressed(MouseButton::Left);
        if full {
            let (sub, _) = crate::menu::pages::workshop_subtabs(
                0,
                p,
                click,
                self.language,
                &mut self.hover,
            );
            if let Some(s) = sub {
                self.pending_subtab = Some(s);
                return None;
            }
        }

        let hdr_y = if full { 22.0 } else { 13.0 };
        let hdr_h = if full { 16.0 } else { 20.0 };

        // Hub internal tabs bar (left-aligned cleanly under Workshop subtabs when full-page)
        if !full {
            let cur_pill = clip_text(
                display_profile(&self.store.active().unwrap_or_default(), self.language),
                72.,
                0.52,
            );
            draw_pill(
                22.,
                hdr_y + 2.5,
                &cur_pill,
                TEXT_SECONDARY,
                SURFACE_0,
                BORDER_SUBTLE,
                0.52,
            );
        }

        let tab_x0 = if full { 22.0 } else { 204.0 };
        let tabs = [
            (HubTab::Store, self.language.text("Browse","云端商店"), tab_x0, 56.0),
            (HubTab::Local, self.language.text("Local","本地配置"), tab_x0 + 60.0, 56.0),
            (HubTab::Upload, self.language.text("Share","上传分享"), tab_x0 + 120.0, 56.0),
        ];
        for (t, lbl, tx, tw) in tabs {
            let r = Rect::new(tx, hdr_y, tw, hdr_h);
            let active = self.tab == t;
            let hovered = r.contains(p);
            if active {
                draw_flat_panel(r, SURFACE_2, BORDER_ACTIVE);
                draw_rectangle(r.x + 2.0, r.bottom() - 2.0, r.w - 4.0, 2.0, ACCENT_GOLD);
            } else if hovered {
                draw_rectangle(r.x, r.y, r.w, r.h, SURFACE_HOVER);
            }
            let lw = text_width(lbl, 0.62);
            text_c(
                lbl,
                r.x + (r.w - lw) * 0.5,
                r.y + (hdr_h - 9.0) * 0.5,
                0.62,
                if active { ACCENT_GOLD } else { TEXT_PRIMARY },
            );
            if hovered && click {
                self.tab = t;
                self.fresh_focus = true;
                self.confirm = false;
                self.confirm_admin_delete = None;
                if t == HubTab::Store && !self.store_loaded {
                    self.request_store_list();
                } else if t == HubTab::Local {
                    self.refresh_local();
                }
            }
        }

        // Author Admin Toggle + Close buttons
        let admin_on = self.admin_password.is_some();
        if self.btn_styled(
            p,
            90,
            Rect::new(386.0, hdr_y, 38.0, hdr_h),
            if admin_on { self.language.text("Admin","管理中") } else { self.language.text("Admin","管理") },
            if admin_on { ButtonStyle::Primary } else { ButtonStyle::Ghost },
            false,
        ) {
            if admin_on {
                self.admin_password = None;
                self.confirm_admin_delete = None;
                self.set_notice("已退出作者管理模式", 0);
            } else if self.retry_at.is_some_and(|t| t > std::time::Instant::now()) {
                self.set_notice("验证过于频繁，请稍候再试", 2);
            } else {
                self.password_purpose = PasswordPurpose::UnlockAdmin;
                self.password = Some(String::new());
            }
        }
        if !full && self.btn_styled(
            p,
            91,
            Rect::new(427.0, hdr_y, 32.0, hdr_h),
            self.language.text("Back","返回"),
            ButtonStyle::Ghost,
            false,
        ) {
            self.cancel_layer();
            return None;
        }

        draw_accent_divider(20.0, if full { 39.5 } else { 36.5 }, 440.0, BORDER_SUBTLE);

        // Active Tab Content
        let result = match self.tab {
            HubTab::Store => self.draw_store_tab(p, profile),
            HubTab::Local => self.draw_local_tab(p, profile),
            HubTab::Upload => self.draw_upload_tab(p, profile),
        };
        if result.is_some() {
            return result;
        }

        // Bottom Status Bar (only if admin bar is not occupying y=236 in Store tab)
        let admin_bar_visible =
            self.tab == HubTab::Store && self.admin_password.is_some() && !self.entries.is_empty();
        if !admin_bar_visible {
            let status_y = 241.0;
            let notice_col = match self.notice_tone {
                1 => AQUA,
                2 => GOLD,
                3 => CORAL,
                _ => IVORY,
            };
            if let Some(until) = self.retry_at {
                let seconds = until
                    .saturating_duration_since(std::time::Instant::now())
                    .as_secs_f32()
                    .ceil() as u32;
                if seconds == 0 {
                    self.retry_at = None;
                    if self.notice == "发布过于频繁" {
                        self.set_notice("冷却已结束，可重新发布", 1);
                    }
                } else {
                    text_c(
                        &format!("{} · 还需等待 {} 秒", self.notice, seconds),
                        22.0,
                        status_y,
                        0.58,
                        GOLD,
                    );
                }
            } else if !self.notice.is_empty() {
                text_c(&clip_text(&self.notice, 330.0, 0.58), 22.0, status_y, 0.58, notice_col);
            } else {
                text_c(self.language.text("Scroll to browse  /  Select a profile to compare","滚轮翻页 · 点击卡片查看详细数值对比"), 22.0, status_y, 0.56, MUTED);
            }
            let hint = self.language.text("Esc Back","Esc 返回");
            let hw = text_width(hint, 0.56);
            text_c(hint, 458.0 - hw, status_y, 0.56, MUTED);
        }
        None
    }
}

#[test]
fn balance_named_profiles_and_import() {
    let dir = std::env::temp_dir().join(format!("lb-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store(dir.clone());
    let mut p = store.startup();
    p.tuning.crossbow.set(crate::gun_settings::Field::Zoom, 2.5);
    let mut hub = offline(store);
    hub.show();
    hub.tab = HubTab::Local;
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

#[cfg(any(test,feature="review"))]
pub fn offline(store: Store) -> Hub {
    Hub {
        language:crate::localization::Language::SimplifiedChinese, pending: None,
        importing: None,
        import_patch: false,
        queued: None,
        store,
        open: false,
        pending_dev: false,
        pending_subtab: None,
        fresh_focus: false,
        names: vec![],
        local_meta: vec![],
        index: 0,
        input: String::new(),
        password: None,
        password_purpose: PasswordPurpose::PublishOfficial,
        admin_password: None,
        pending_admin_pass: None,
        notice: String::new(),
        notice_tone: 0,
        confirm: false,
        confirm_admin_delete: None,
        cloud: None,
        official: None,
        retry_at: None,
        updates: mpsc::channel().1,
        manifest: None,
        install: None,
        progress: Default::default(),
        hover: Default::default(),
        scroll: 0,
        tab: HubTab::Local,
        sort: SortMode::Featured,
        entries: vec![],
        selected_entry: None,
        store_scroll: 0,
        local_scroll: 0,
        liked_ids: HashSet::new(),
        store_loaded: true,
        patch: true,
        upload_title: String::new(),
        upload_author: "玩家".into(),
        upload_desc: String::new(),
        upload_field: UploadField::Title,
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
    hub.tab = HubTab::Local;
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
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    let store = Store(root.join("本地 方案"));
    let p = store.startup();
    let mut hub = offline(store);
    hub.show();
    hub.tab = HubTab::Local;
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

#[test]
fn workshop_sorting_and_glyph_coverage() {
    let mut hub = offline(Store(std::path::PathBuf::new()));
    let stats = Profile::legacy().stats();
    hub.entries = vec![
        StoreEntry {
            schema: 1,
            game_version: String::new(),
            is_patch: false,
            id: 1,
            crc: 0x1111,
            title: "社区热门".into(),
            author: "A".into(),
            desc: "desc".into(),
            official: false,
            downloads: 50,
            likes: 3,
            updated_at: 100,
            stats: stats.clone(),
        },
        StoreEntry {
            schema: 1,
            game_version: String::new(),
            is_patch: false,
            id: 2,
            crc: 0x2222,
            title: "高赞神图".into(),
            author: "B".into(),
            desc: "desc".into(),
            official: false,
            downloads: 10,
            likes: 30,
            updated_at: 200,
            stats: stats.clone(),
        },
        StoreEntry {
            schema: 1,
            game_version: String::new(),
            is_patch: false,
            id: 3,
            crc: 0x3333,
            title: "官方基准".into(),
            author: "官方".into(),
            desc: "desc".into(),
            official: true,
            downloads: 5,
            likes: 1,
            updated_at: 50,
            stats,
        },
    ];
    hub.sort = SortMode::Featured;
    assert_eq!(hub.sorted_entries()[0].id, 3);
    hub.sort = SortMode::Downloads;
    assert_eq!(hub.sorted_entries()[0].id, 1);
    hub.sort = SortMode::Likes;
    assert_eq!(hub.sorted_entries()[0].id, 2);
    hub.sort = SortMode::Newest;
    assert_eq!(hub.sorted_entries()[0].id, 2);

    // Ensure our Workshop UI labels have valid glyphs in embedded font
    let font = fontdue::Font::from_bytes(
        include_bytes!("../assets/fonts/lantern-ui-sc.ttf") as &[u8],
        fontdue::FontSettings::default(),
    )
    .unwrap();
    let lang=crate::localization::Language::SimplifiedChinese;
    for label in [
        "灯下配置商店",
        "云端商店",
        "本地配置",
        "上传分享",
        lang.text("Featured","综合推荐"),
        lang.text("Popular","最热下载"),
        lang.text("Top rated","最多点赞"),
        "最新发布",
        "下载并立即启用",
        "仅保存本地",
        "点赞",
        "设为官方",
        "删除配置",
        "上传到开源商店",
        "发布为官方配置",
        "作者管理",
        "管理中",
    ] {
        for c in label.chars() {
            assert!(font.lookup_glyph_index(c) != 0, "missing glyph: {c}");
        }
    }
}

#[test]
fn schema_export_modes() {
    let dir = std::env::temp_dir().join(format!("lb-export-{}", std::process::id()));
    let mut h = offline(Store(dir.clone()));
    let mut p = Profile::factory();
    p.combat.max_hp = 185.;
    for (patch, n) in [(true, "Patch"), (false, "Full")] {
        h.patch = patch;
        h.input = n.into();
        assert_eq!(h.action(1, &p).unwrap().unwrap().crc(), p.crc());
        h.refresh_local();
        h.index = h.names.iter().position(|s| s == n).unwrap();
        let file = dir.join(format!("{n}.json"));
        h.share(true, |_| Ok(Some(file.clone()))).unwrap();
        let (q, schema, mode) = Profile::read_mode(&file).unwrap();
        assert_eq!((q.crc(), schema, mode), (p.crc(), 2, patch));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature="review")]
pub fn review(p:&Profile,local:bool,lang:crate::localization::Language){
 let mut h=offline(Store(std::env::temp_dir().join("review23-profiles")));
 h.open=true;
 if local{let _=h.store.save("Valley",p,false);h.refresh_local();}else{
 h.tab=HubTab::Store;
 for (i,title) in ["河谷联防","空白生存","沿岸巡逻"].iter().enumerate(){
 let mut cfg=p.clone();if i==1{cfg.guards.clear()}else if i==2{cfg.guards.retain(|g|!g.zone)}
 h.entries.push(StoreEntry{schema:2,game_version:"v23".into(),is_patch:false,id:i as u32+1,crc:cfg.crc(),title:lang.text(["Valley","Empty","Coast"][i],title).to_string(),author:"Local".into(),desc:lang.text("Offline sample","离线验收样例").into(),official:false,downloads:0,likes:0,updated_at:0,stats:cfg.stats()});}
 }
 let mut menu=crate::menu::MenuSystem::new();menu.stack.push(crate::menu::MenuPage::Workshop);h.draw_lobby(Vec2::ZERO,p,&mut menu,lang);
}
