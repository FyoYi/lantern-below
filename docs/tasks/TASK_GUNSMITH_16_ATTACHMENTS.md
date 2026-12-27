# 《灯下遗迹》（Lantern Below）硬核枪匠 16 配件扩展 + 全属性开发者调参系统 任务书

请基于当前最新整合分支代码完成**配件系统全面升级**：将配件从 10 款扩充至 **16 款（6 大槽位不变）**，引入**硬核枪匠“全属性统一模板”**（每个配件均支持全部 22 项独立数值调节，不设模糊合并滑块，UI 顶部汇总展示只读「操作性评分」），并将配件参数完整纳入 **开发者模式调参、配置文件持久化、旧配置兼容补齐、CRC32 校验、配置商店云端同步、联机房主同步、图鉴试装与训练场货架/战利品池**。

---

## 一、设计总原则

1. **硬核枪匠权衡基调**：几乎所有配件出厂默认值都遵循“一得一失”的鲜明流派取舍（强控枪/强隐蔽/强射程/强弹容对应操作性或声光代价；极致机动对应后坐与稳定代价）。
2. **保持现有 6 大槽位不变**（`AttachmentSlot`：`Muzzle` 枪口 / `Optic` 倍镜 / `Foregrip` 握把 / `Magazine` 弹匣 / `Stock` 枪托 / `Tactical` 下挂），不破坏现有背包、图鉴与联机 6 槽结构。
3. **不锁死逐枪默认权限**：所有 7 把远程武器继续由用户在开发者模式的逐枪配件勾选面板中自由取舍；3 把冷兵器无配件槽。
4. **“全配件共享全属性模板”**：**任意一款配件都可以独立调节全部 22 项独立属性**（例如玩家在开发者模式中完全可以给倍镜调后坐、给握把调受击稳定、给消音器调弹速等），所有属性均为独立细项（不设会与细项重复叠加的总“操作性”滑块），在开发者模式面板顶部计算并展示一个只读的 **「操作性评分（Handling）」** 供调参参考。
5. **保持 `PROTOCOL_VERSION = 24` 与旧存档/旧配置向后兼容**：
   - `AttachmentKind` 恰好扩展至 **16 款（索引 `0..15`）**，完美适配现有 `u16` 位掩码（`WeaponProfiles.masks` 与 `WeaponAttachments` 联机位图）。
   - **重要避坑**：检查 `src/net/protocol.rs:1317` 的 `if mask >> AttachmentKind::ALL.len() != 0` —— 当 `ALL.len() == 16` 时，对 `u16` 执行 `>> 16` 会触发 Rust 移位溢出 panic！必须改为 `u32::from(mask) >> AttachmentKind::ALL.len() != 0`（以及检查所有 `1 << AttachmentKind::ALL.len()` 均用 `u32`）。
   - 旧版配置包 / JSON 缺少 `attachments` 段或缺少新增 6 款配件字段时，必须自动以出厂默认值无缝补齐，绝不报错或覆盖用户已调武器/战斗数值。

---

## 二、16 款配件完整清单（10 旧 + 6 新）与出厂默认数值

> **枚举顺序要求**：保留现有 10 个枚举项索引 `0..9` 不变，将新增 6 款追加在末尾 `10..15`，保证历史 JSON/配置索引零错位：
> - 现有 `0..9`：`MuzzleBrake`、`VerticalGrip`、`Suppressor`、`RedDot`、`Scope4`、`Scope8`、`Extended`、`Quick`、`Stock`、`Laser`
> - 新增 `10..15`：`FlashHider`（消焰器）、`Choke`（收束器）、`Scope2`（2倍镜）、`AngledGrip`（直角握把）、`LightGrip`（轻型握把）、`LightStock`（轻型折叠托）

### 统一 22 项独立属性模板（`AttachmentTuning`）

所有数值均采用直观、无歧义的语义（乘法类为百分比修正，如 `-22%` 表示 `×0.78`，`+15%` 表示 `×1.15`；加减类为绝对增量，如 `AimLook +60px`、`Zoom +0.0`），多配件装备时乘法项相乘（并设合理安全上下限防止变 0 或负数）、加减项相加：

| 分组 | # | 属性键（JSON Key） | 中文名 | 联动武器字段 / 机制 | 建议调参范围 |
|---|---:|---|---|---|---|
| **A. 操控与机动（汇总为只读操作性评分）** | 1 | `aim_time_pct` | 举镜耗时 % | `Field::AimTime`（负=更快举镜） | `-60% ~ +120%` |
| | 2 | `reload_time_pct` | 整匣换弹 % | `Field::ReloadTime`（负=更快换弹） | `-60% ~ +120%` |
| | 3 | `round_load_pct` | 单颗装填 % | `Field::RoundLoadTime`（霰弹/单发装填） | `-60% ~ +120%` |
| | 4 | `draw_stow_pct` | 切枪/收枪耗时 % | `Field::DrawTime` & `Field::StowTime`（负=更快切枪） | `-60% ~ +120%` |
| | 5 | `move_scale_pct` | 持枪移速 % | `Field::MoveScale`（正=更快） | `-40% ~ +40%` |
| | 6 | `ads_move_pct` | 开镜移速 % | `Field::AdsMove`（正=更快） | `-50% ~ +50%` |
| | 7 | `reload_move_pct` | 换弹移速 % | `Field::ReloadMove`（正=更快） | `-50% ~ +50%` |
| | 8 | `ads_turn_pct` | 开镜转速 % | `Field::AdsTurn`（正=转得更快） | `-60% ~ +60%` |
| **B. 后坐与稳定** | 9 | `recoil_pct` | 后坐力 % | `Field::Recoil`（负=更稳） | `-70% ~ +100%` |
| | 10 | `camera_shake_pct` | 镜头抖动 % | `Field::CameraShake`（负=更稳） | `-70% ~ +100%` |
| | 11 | `recovery_pct` | 后坐恢复速率 % | `Field::Recovery`（正=回正更快） | `-50% ~ +100%` |
| | 12 | `stability_pct` | 受击稳定 % | `Field::Stability`（正=受击更不易飘） | `-60% ~ +100%` |
| **C. 精准与枪口扩散** | 13 | `muzzle_spread_pct` | 子弹固有扩散 % | `Field::MuzzleSpread`（霰弹/枪管固有散布） | `-70% ~ +100%` |
| | 14 | `hip_spread_pct` | 腰射扩散 % | `Field::HipSpread`（腰射基准散布） | `-70% ~ +100%` |
| | 15 | `ads_spread_pct` | 开镜扩散 % | `Field::AdsSpread`（开镜精准度） | `-70% ~ +100%` |
| | 16 | `move_spread_pct` | 移动/跳跃扩散 % | `Walk/Run/AimWalk/AirSpread` 动态扩散倍率 | `-70% ~ +100%` |
| | 17 | `bloom_pct` | 连射膨胀 % | `Field::Bloom`（每发连射扩圈速度） | `-70% ~ +100%` |
| | 18 | `decay_pct` | 散布恢复速率 % | `Field::Decay`（正=收圈更快） | `-50% ~ +100%` |
| **D. 弹道、视野、弹容与声光** | 19 | `mag_capacity_pct` | 弹匣容量 % | `Field::Capacity`（正=扩容，小弹容按最小+1/+2兜底；负=减容） | `-50% ~ +150%` |
| | 20 | `range_pct` / `speed_pct` | 射程 % / 弹速 % | `Field::Range`、`Field::Speed`（拆为独立两项 `range_pct`、`speed_pct`） | `-40% ~ +80%` |
| | 21 | `aim_look_px` / `zoom_delta` | 镜头前探 px / 开镜倍率 Δ | `Field::AimLook`（px 增量）、`Field::Zoom`（允许负值拉远广角或正值放大，总 Zoom 安全限制在 `0.65 ~ 2.5`） | `0 ~ +240px` / `-0.40 ~ +1.00` |
| | 22 | `flash_pct` / `attack_sound_pct` / `reload_sound_pct` | 火光 % / 枪声 % / 换弹声 % | `Field::Flash`（`-100%` 即零火光）、`attack_sound`、`reload_sound` | `-100% ~ +100%` |

*(注：以上 A~D 展开为 25 个独立标量字段，全部归入 4 个清晰分组，无歧义、无重叠！UI 顶部另计算只读「操作性评分」= 综合反映举镜、换弹、切枪、移速的净加减百分比。)*

---

### 各槽位 16 款配件出厂默认值（已与策划逐一确认）

> 未列出的字段默认为 `0`（无改动）。

#### 第 1 类：枪口（Muzzle，4 款）
1. **枪口制退器（`MuzzleBrake`，现有）** — 连发压枪，声光暴露 + 轻拖操作性
   - `recoil_pct: -22`、`camera_shake_pct: -18`、`bloom_pct: -20`、`move_spread_pct: -10`
   - `flash_pct: +35`、`attack_sound_pct: +18`、`aim_time_pct: +6`、`draw_stow_pct: +6`、`move_scale_pct: -2`
2. **消音枪管（`Suppressor`，现有）** — 极致隐蔽，降弹速 + 明显拖慢操作性
   - `attack_sound_pct: -60`（且保持现有程序化消音枪声）、`flash_pct: -100`（零火光）
   - `recoil_pct: -8`、`bloom_pct: -6`、`muzzle_spread_pct: -5`
   - `speed_pct: -10`、`aim_time_pct: +14`、`draw_stow_pct: +14`、`reload_time_pct: +6`、`move_scale_pct: -4`
3. **消焰器（`FlashHider`，新增）** — 轻量化全能隐蔽，代价极低
   - `flash_pct: -100`（零火光）、`attack_sound_pct: -15`、`recoil_pct: -10`、`bloom_pct: -8`
   - `aim_time_pct: +4`、`draw_stow_pct: +4`
   - *枪口延伸几何*：在 `weapon_art.rs` & `carbine.rs::bore()` 中同步加入消焰器枪口延伸像素（约 `+5px` 开口叉形消焰器外观），确保 360° 弹道/火光/激光矩阵零误差。
4. **收束器（`Choke`，新增）** — 极致压缩固有扩散（霰弹集束核心），牺牲后坐与动态控枪
   - `muzzle_spread_pct: -35`、`range_pct: +12`
   - `recoil_pct: +16`、`move_spread_pct: +12`、`flash_pct: +10`、`aim_time_pct: +10`、`draw_stow_pct: +10`、`move_scale_pct: -3`
   - *枪口延伸几何*：在 `weapon_art.rs` & `carbine.rs::bore()` 中加入短粗收束器延伸（约 `+4px`）。

#### 第 2 类：倍镜（Optic，4 款）
5. **红点瞄准镜（`RedDot`，现有）** — 极速近战快镜
   - `aim_look_px: +28`、`aim_time_pct: -18`、`ads_spread_pct: -8`、`ads_turn_pct: +10`、`draw_stow_pct: -4`、`zoom_delta: 0.0`
6. **2 倍镜（`Scope2`，新增）** — 中近距全能镜，填补红点到 4 倍断层
   - `aim_look_px: +60`、`ads_spread_pct: -16`、`ads_turn_pct: -8`、`aim_time_pct: +9`、`draw_stow_pct: +6`、`move_scale_pct: -2`、`zoom_delta: 0.0`
7. **4 倍镜（`Scope4`，现有）** — 中远距精确瞄镜
   - `aim_look_px: +105`、`ads_spread_pct: -22`、`ads_turn_pct: -18`、`ads_move_pct: -10`、`aim_time_pct: +16`、`draw_stow_pct: +12`、`move_scale_pct: -4`、`zoom_delta: 0.0`
8. **8 倍镜（`Scope8`，现有）** — 远距狙击镜，近战笨重
   - `aim_look_px: +170`、`ads_spread_pct: -28`、`ads_turn_pct: -30`、`ads_move_pct: -22`、`aim_time_pct: +26`、`draw_stow_pct: +18`、`move_scale_pct: -6`、`zoom_delta: 0.0`

#### 第 3 类：握把（Foregrip，3 款）
9. **垂直握把（`VerticalGrip`，现有）** — 连续压枪扫射流
   - `recoil_pct: -22`、`camera_shake_pct: -16`、`bloom_pct: -16`、`recovery_pct: +10`
   - `aim_time_pct: +10`、`draw_stow_pct: +8`、`move_scale_pct: -3`
10. **直角/三角握把（`AngledGrip`，新增）** — 机动快镜跟枪流
    - `aim_time_pct: -22`、`draw_stow_pct: -15`、`ads_move_pct: +12`、`ads_turn_pct: +10`、`recoil_pct: -6`
    - `bloom_pct: +6`
11. **轻型握把（`LightGrip`，新增）** — 精准单点/受击稳定流（点射极神，泼水易飘）
    - `ads_spread_pct: -22`、`stability_pct: +20`、`aim_time_pct: -10`
    - `bloom_pct: +12`

#### 第 4 类：弹匣（Magazine，2 款）
12. **扩容弹匣（`Extended`，现有）** — 高续航火力，牺牲换弹与操作性
    - `mag_capacity_pct: +35`（小容量武器保持最小 +1/+2 兜底，大弹匣按比例四舍五入）
    - `reload_time_pct: +16`、`round_load_pct: +10`、`aim_time_pct: +10`、`draw_stow_pct: +10`、`move_scale_pct: -4`
13. **快速弹匣（`Quick`，现有）** — 极速换弹与走位，拔插声更响
    - `reload_time_pct: -26`、`round_load_pct: -22`、`reload_move_pct: +15`、`aim_time_pct: -6`、`draw_stow_pct: -6`
    - `reload_sound_pct: +15`

#### 第 5 类：枪托（Stock，2 款）
14. **战术枪托（`Stock`，现有）** — 均衡控枪与回正
    - `recoil_pct: -14`、`recovery_pct: +18`、`stability_pct: +18`、`decay_pct: +12`
    - `aim_time_pct: +4`、`draw_stow_pct: +4`、`move_scale_pct: -2`
15. **轻型折叠托（`LightStock`，新增）** — 跑打机动极限流，牺牲后坐与稳定
    - `move_scale_pct: +8`、`ads_move_pct: +16`、`aim_time_pct: -16`、`draw_stow_pct: -20`
    - `recoil_pct: +10`、`camera_shake_pct: +12`、`stability_pct: -12`

#### 第 6 类：下挂 / 战术（Tactical，1 款）
16. **红镭射（`Laser`，现有）** — 近战腰射/跑打/快举神器（保留已实装的 224px 全员可见红激光线作为天然战术暴露代价）
    - `hip_spread_pct: -30`、`move_spread_pct: -20`、`aim_time_pct: -12`、`muzzle_spread_pct: -5`
    - `draw_stow_pct: +2`（+ 224px 实体红激光线敌我可见）

---

## 三、全链路实装要求

### 1. 配件效果真实全链路生效（单机 + 联机客户端预测 + 权威服务端 + Bot）
- 请确认上述全部独立字段**全部接入真实战斗结算**（绝不出现“面板能调但局内无效”的假参数）：
  - `aim_time_pct` → `Aim` 举镜耗时
  - `reload_time_pct` / `round_load_pct` → 弹匣换弹 & 单发装填耗时
  - `draw_stow_pct` → 切枪 `DrawTime` / 收枪 `StowTime`
  - `move_scale_pct` / `ads_move_pct` / `reload_move_pct` / `ads_turn_pct` → 移动速度与开镜转速
  - `recoil_pct` / `camera_shake_pct` / `recovery_pct` / `stability_pct` → 后坐、镜头抖动、后坐恢复、受击抗抖/稳定
  - `muzzle_spread_pct` / `hip_spread_pct` / `ads_spread_pct` / `move_spread_pct` / `bloom_pct` / `decay_pct` → 固有散布、腰射/开镜/移射/跳跃散布、连射膨胀与收圈速率
  - `mag_capacity_pct` → 弹匣容量（含换弹上限、装卸扩容弹匣时余弹安全裁剪与背包同步）
  - `range_pct` / `speed_pct` → 弹丸最大射程与飞行速度（同时正确映射 `damage_curve` 归一化距离）
  - `aim_look_px` / `zoom_delta` → 360° 各向同性开镜视野（单机 `client_app.rs` + 联机 `online.rs` 均生效！注意 `zoom_delta` 支持 `< 0` 拉远与 `> 0` 放大，结果 clamp 到 `[0.65, 2.5]`）
  - `flash_pct` → 枪口火光强度（当合成倍率 `<= 0.01` 时完全消除枪口火光，消音器 & 消焰器均满足零火光）
  - `attack_sound_pct` / `reload_sound_pct` → 声学传播距离与声波提示半径（消音器额外保留程序化消音枪声）
- 注意：**配件参数不再写死在 `const fn effects()`**，而是从当前生效的 `Profile`（`profile::current(...)` / `WeaponProfiles` 或 `Profile.attachments`）读取！单机、训练场、Bot、联机房间（使用房主同步的 `Profile`）必须全部读同一份活动配件表。

### 2. 配置持久化、CRC32、配置商店与联机房主同步
- 在 `Profile`（[src/profile.rs](file:///d:/TestG/src/profile.rs)）中新增 `pub attachments: AttachmentProfiles`（含全部 16 款配件的独立配置 + `#[serde(default)]` 兼容旧配置）。
- 同步接入：
  - 本地磁盘 `config/attachments.json`（及配置中心 `config/profiles/<name>/` 方案导入/导出）；
  - `Profile::crc()` 校验号计算（改配件数值会正确更新 CRC32）；
  - 配置商店上传/下载与联机房主配置临时同步（退出联机后完整恢复玩家个人配件配置）。

### 3. 开发者模式「配件调参」页面（保持扁平深炭+暖金统一视觉）
- 在开发者模式中新增独立入口/分页：**「配件调参 / ATTACHMENTS」**。
- 界面设计：
  - 顶部/左侧按 6 大槽位分组展示 16 款配件图标与名称（高亮当前选中配件，并附带一键「恢复该配件默认」与「全部配件恢复默认」按钮）；
  - 右侧顶部显示该配件的名称、槽位、特质标识（如“零火光 / 消音 / 可见红激光”）以及**只读汇总「操作性评分（Handling）」**（根据举镜/换弹/切枪/移速综合换算并红绿着色）；
  - 下方按 **4 个清晰分组（操控机动 / 后坐稳定 / 精准扩散 / 弹道视野声光）** 展示全部独立数值调节行，支持点击步进/拖拽/精确数值编辑，实时写入当前方案并立即在训练场/局内生效；
  - 武器图鉴（Codex）6 槽试装浮层与背包悬浮提示的配件属性文案改为**动态读取当前活动 `AttachmentProfiles` 生成**（显示所有非零项的正绿/负红属性摘要，不再写死静态字符串！）。

### 4. 美术资源、装枪几何、货架与战利品池
- **独立像素图标（`src/gear_art.rs`）**：为新增 6 款配件（消焰器、收束器、2倍镜、直角握把、轻型握把、轻型折叠托）绘制辨识度极高的像素图标（通过原有 `opaque > 40` 等画质单测）。
- **逐枪动态装枪贴图 & 360° 弹道对齐（`src/weapon_art.rs` & `src/carbine.rs`）**：
  - 为新增 6 款配件在全部 7 把远程武器上绘制合适的装配贴图，确保不遮挡弹匣、不悬空、与邻槽配件无穿模冲突；
  - 消焰器与收束器的枪口延伸同步接入 `carbine::bore()`，并把它们纳入 `weapon_art::parity_raster_vs_launch` 全角度 360° 几何对齐矩阵验证（零偏差）！
- **训练场货架（单机 `facility.rs` + 联机 `authority.rs`）**：把新增 6 款配件全部摆上军械库配件货架（排版整齐不重叠，支持自动补货）。
- **战利品与空投刷出（`survival.rs`、`combat.rs`）**：将新增 6 款配件合理纳入地图地面刷新与空投补给箱战利品池。

---

## 四、严格红线（禁止破坏的现有内容）

1. **禁止修改 `config/weapons/`、`config/combat.json` 中用户已手调的武器与战斗数值**。
2. **保持 `PROTOCOL_VERSION = 24` 不变**（16 款配件正好 16-bit，修复 `u16` 移位边界即可，不改联机包格式）。
3. **保留近期全部 UI/UX、HiDPI、统一小地图/大地图、PUBG 四段能量条、全模式去特供、360° 弹道对齐、各向同性开镜、动态燃烧弹、可见红激光、涉水/原地起跳锁惯性等全部既有功能**。
4. **保持 `CapsLock` 默认地图键与 AI 角色命名（`DeepSeek/Gemini/GPT/MiniMax`）**。

---

## 五、验收测试与编译命令

请补充自动化单元测试覆盖：
1. **16 配件位图与协议往返测试**：验证全部 16 款配件（含索引 `10..15` 与全满 6 槽组合）的 `WeaponAttachments` 编码/解码、无 `u16` 移位溢出、无 `duplicate socket` 冲突。
2. **旧配置向后兼容 + CRC32 + 序列化往返测试**：旧 `Profile` JSON（不含 `attachments`）加载后自动补齐全部 16 款出厂默认值；修改任意配件任意属性后 JSON 往返精确一致且 CRC32 发生变化。
3. **全属性实战生效测试**：验证修改任意配件的每一大类属性（操控/后坐/扩散/弹容/射程/弹速/前探/Zoom/火光/声音）都能真实反映到武器射击、换弹、举镜、移动、视野、火光与声波传播上，且零副作用串扰。
4. **360° 枪口几何矩阵扩展测试**：`weapon_art::parity_raster_vs_launch` 覆盖裸枪 + 制退器 + 消音器 + 消焰器 + 收束器全部 5 种枪口态，误差 `< 0.001px`。
5. **美术图标与装枪贴图防穿模测试**：全部 16 款配件图标与全枪装枪贴图通过 `gear_art` 与 `weapon_art` 回归测试。

完成后运行以下全部命令并汇报结果：
```powershell
cargo check --bin lantern-below
cargo check --no-default-features --features server --bin lantern-server
cargo test --lib
cargo test --no-default-features --features server --lib
cargo build --release --bin lantern-below
cargo build --release --no-default-features --features server --bin lantern-server
```
