# 任务书：接入 10 款真实命名新武器（含空投专属 Groza / Mk14）、差异化配件白名单与 6 槽动态装枪

- **基线分支**：`integration/loot-airdrop-v25-base-20261229`（基于 `1e62f8e`）
- **建议开发分支**：`feature/new-weapons-10-v26-20261229`
- **交付验收报告**：完成后将完整测试与核验记录写入 `docs/tasks/REPORT_NEW_WEAPONS_10.md`
- **已验收美术素材**：10 张用户已终审通过的原生像素 PNG 均已随本基线提交在 `docs/tasks/new_weapons_sprites/` 下，**请直接原样复制使用，不要重绘或篡改像素**。

---

## 一、核心红线（严禁触碰）

1. **禁止改动已有手调数值文件**：不得修改以下已有配置文件的任何参数：
   - `config/combat.json`
   - `config/attachments.json`
   - 已有 8 份旧武器配置：`config/weapons/{carbine,crossbow,melee,pistols-pistol,shotgun,smgs-v9,snipers-frost,snipers-sniper}.json`
   - 仅允许**新增** 10 份新武器 JSON 配置（见第五节）。
2. **禁止破坏旧武器枚举序号与旧存档/配置兼容**：
   - `WeaponKind` 原有 10 个变体及其序号 `0..=9`（`Dagger(0), Saber(1), Spear(2), Crossbow(3), Pistol(4), Carbine(5), Rifle(6), Shotgun(7), Catalog2(8), Frost(9)`）**必须 100% 保持不变**。
   - 10 款新武器必须按固定顺序**追加在 `Frost` 之后**（序号 `10..=19`）。
   - 旧版 `config/profiles/*.json` 方案载入时必须自动从出厂默认补全这 10 把新枪的数值与配件白名单，不得报错、不得清空旧配置。
3. **保留所有原有热兵器共存**：原有旧步枪、旧冲锋、旧泵喷、旧狙、霜降重狙、手枪、十字弩、冷兵器全部保留，与 10 款新武器共存于训练场、武器图鉴、开发者调参面板、自定义房间与生存模式。
4. **保持默认键位与角色名**：不改默认地图键 `CapsLock`，不改 AI 角色名（`DeepSeek/Gemini/GPT/MiniMax`）。
5. **所有枪械走同一权威架构**：单人、局域网、独服、训练场、生存模式、自定义房间统一使用同一套武器属性、配件白名单、弹道、后坐力与空投/搜刮同步链路。

---

## 二、10 款新武器清单与素材归位

请将 `docs/tasks/new_weapons_sprites/*.png` 原样复制到对应 `assets/firearms/<group>/<id>.png` 目录：

| 序号 | 枚举名 | 真实展示名（中/英同） | 分类目录 `group` | 文件路径 `assets/firearms/...` | 裸枪尺寸 | 口径 `AmmoCaliber` | 刷新定位 |
| :---: | :--- | :--- | :--- | :--- | :---: | :--- | :--- |
| 10 | `S686` | `S686` | `shotguns` | `assets/firearms/shotguns/s686.png` | `34×9` | `Gauge12` | 生存地面 + 常规模式 |
| 11 | `S12K` | `S12K` | `shotguns` | `assets/firearms/shotguns/s12k.png` | `33×11` | `Gauge12` | 生存地面 + 常规模式 |
| 12 | `Akm` | `AKM` | `rifles` | `assets/firearms/rifles/akm.png` | `32×11` | `Mm762` | 生存地面 + 常规模式 |
| 13 | `M16A4` | `M16A4` | `rifles` | `assets/firearms/rifles/m16a4.png` | `32×11` | `Mm556` | 生存地面 + 常规模式 |
| 14 | `Groza` | `Groza` | `rifles` | `assets/firearms/rifles/groza.png` | `31×13` | `Mm762` | **空投专属**（加入 `AIRDROP_WEAPONS`） |
| 15 | `Pp19Bizon` | `PP-19 Bizon` | `smgs` | `assets/firearms/smgs/pp19_bizon.png` | `28×10` | `Mm9` | 生存地面 + 常规模式 |
| 16 | `Mp5` | `MP5` | `smgs` | `assets/firearms/smgs/mp5.png` | `26×11` | `Mm9` | 生存地面 + 常规模式 |
| 17 | `Mini14` | `Mini 14` | `dmrs` | `assets/firearms/dmrs/mini_14.png` | `34×10` | `Mm556` | 生存地面 + 常规模式 |
| 18 | `Slr` | `SLR` | `dmrs` | `assets/firearms/dmrs/slr.png` | `37×10` | `Mm762` | 生存地面 + 常规模式 |
| 19 | `Mk14` | `Mk14` | `dmrs` | `assets/firearms/dmrs/mk14.png` | `38×10` | `Mm762` | **空投专属**（加入 `AIRDROP_WEAPONS`） |

> **空投武器池更新**：`src/editor/combat.rs` 中将
> ```rust
> pub const AIRDROP_WEAPONS: &[WeaponKind] = &[WeaponKind::Frost, WeaponKind::Groza, WeaponKind::Mk14];
> ```
> 生存模式地面 `stock_homes` 必须排除 `AIRDROP_WEAPONS`（即地面绝不刷 `Frost / Groza / Mk14`），仅由空投箱产出。

---

## 三、`build.rs` 与核心枚举/分类扩展

1. **枚举顺序与显式语义变体名**（`build.rs`）：
   - 保持 `0..=9` 完全不变：`Dagger, Saber, Spear, Crossbow, Pistol, Carbine, Rifle, Shotgun, Catalog2, Frost`。
   - 对上述 10 个新文件映射为显式语义变体名并按表二固定顺序追加在 `Frost` 之后：`S686, S12K, Akm, M16A4, Groza, Pp19Bizon, Mp5, Mini14, Slr, Mk14`（同时将它们按同样顺序追加进 `FIREARMS` 数组，确保原有 `FIREARMS[0..=3]` 索引不漂移！）。
   - 新增导出分类常量：
     - `pub const SHOTGUNS: &[WeaponKind]`（包含 `WeaponKind::Shotgun` + `shotguns` 组：`Shotgun, S686, S12K`）
     - `pub const DMRS: &[WeaponKind]`（包含 `dmrs` 组：`Mini14, Slr, Mk14`）
   - `RIFLES` 包含 `Carbine, Akm, M16A4, Groza`；`SMGS` 包含 `Catalog2, Pp19Bizon, Mp5`。
2. **分类与 UI 入口对齐**：
   - `src/weapon_settings.rs` 的 `CATEGORIES` 更新为：
     - `("RIFLES", "突击步枪", crate::weapon::RIFLES)`
     - `("DMRS", "射手步枪", crate::weapon::DMRS)`
     - `("SHOTGUNS", "霰弹枪", crate::weapon::SHOTGUNS)`
     - `("SMGS", "冲锋枪", crate::weapon::SMGS)`
     - `("PISTOLS", "手枪", crate::weapon::PISTOLS)`
     - `("SNIPERS", "狙击枪", crate::weapon::SNIPERS)`
     - `("COLD", "冷兵器", &[...])`
   - 确认大厅武器图鉴（Armory）、开发者枪械调参菜单（`gun_menu.rs`）、守卫编辑器武器选择器、自定义房间武器池都能正常展示、切换、滚动/翻页查看全部 20 款武器，无裁切、无越界 panic。
3. **枪械行为分类**：
   - 10 把新枪全部为 `magazine_fed() == true`（其中 `S686` 为 2 发整仓快速重装双管多弹丸，`S12K` 为 5 发弹匣半自动多弹丸，`Arm::Magazine` 现已原生支持 `pellets > 1`，请核验多弹丸枪械在 `Arm::Magazine` 下的发射、收束器扩散修正、后坐力与联机弹迹同步完全正常！）。
   - `WeaponKind::obstacle_hit_units`：
     - `SHOTGUNS`（含 `S686`, `S12K`）：按 3 发满弹丸打碎可破坏障碍（每颗弹丸分摊）；
     - `DMRS`（含 `Mini14`, `Slr`, `Mk14`）：建议 5 枪打碎（介于步枪 10 枪与栓狙/弩 2 枪之间）；
     - 其余步枪/冲锋枪：10 枪打碎。
   - `WeaponClass::from_weapon`（`src/editor/ai.rs`）：
     - `Some("shotguns") => Self::Shotgun`
     - `Some("dmrs") => Self::Rifle`（或新增/按中远距半自动点射偏好处理，确保 AI 拿 DMR 会拉中远距精确点射，拿 `S686`/`S12K` 会按霰弹近战走位！）
     - 同时更新 `weapon_base_rating`，给新武器合理的 AI 选枪评分（空投枪 `Groza`/`Mk14` 高优先级）。
   - `SoundKind::from_weapon`（`src/sound_print.rs`）：
     - `Some("shotguns") | Some("snipers") | Some("dmrs") => Self::HeavyShot`（`S686/S12K` 霰弹轰鸣与 `SLR/Mk14` 重型枪声，或按口径区分，声音传播距离与 `weapon_settings.rs` 的 `default_attack_sound` 协调）。
   - `WeaponProfiles::name`（`src/weapon_settings.rs`）：
     - 显式返回表二真实展示名（`S686`, `S12K`, `AKM`, `M16A4`, `Groza`, `PP-19 Bizon`, `MP5`, `Mini 14`, `SLR`, `Mk14`），不显示小写下划线文件名。
4. **枪声音效**：
   - 为 `shotguns`、`rifles`、`smgs`、`dmrs` 各提供辨识度良好的独立枪声 `.wav`（放置于对应 `assets/firearms/<group>/<id>.wav` 或按武器特点程序合成高质量单声道 WAV 提交入库，确保每把枪开火都有清晰不刺耳、符合口径/枪种质感的独立枪声，消音器挂载时自动走现有消音衰减与音色处理）。

---

## 四、口径、备弹与生存刷物/空投规则

1. **`src/ammo.rs`**：
   - `AmmoCaliber::for_weapon` 按表二返回对应口径（不新增第 7 种口径，全部复用现有 6 种口径）：
     - `S686 | S12K => Some(Gauge12)`
     - `Akm | Groza | Slr | Mk14 => Some(Mm762)`
     - `M16A4 | Mini14 => Some(Mm556)`
     - `Pp19Bizon | Mp5 => Some(Mm9)`
   - `AmmoCaliber::reserve` 为这 10 把新枪提供合理默认值（如步枪/冲锋 90、射手步枪 40、霰弹 16），且在 `gun_menu.rs` / `balance.rs` 中不破坏旧字段。
2. **生存模式地面刷新（`src/editor/combat/survival/supply.rs`）**：
   - `stock_homes` 地面枪池扩展为全部非空投、非 Magnum 热兵器：
     - 原有：`Carbine, Pistol, Shotgun, Rifle, Crossbow, Catalog2`
     - 新增地面 8 把：`S686, S12K, Akm, M16A4, Pp19Bizon, Mp5, Mini14, Slr`
     - **严禁进入地面枪池**：`Frost, Groza, Mk14`（空投专属）。
   - 跟枪弹数量 `paired(w, air)`：
     - `Carbine / Akm / M16A4 / Groza / Catalog2 / Pp19Bizon / Mp5`（步枪/冲锋）：`60` 发
     - `Shotgun / S686 / S12K`（霰弹）：`16` 发
     - `Mini14 / Slr`（地面射手）：`30` 发；`Mk14`（空投射手）：`40` 发
     - `Rifle / Pistol`：`30` 发；`Frost`（空投重狙）：`20` 发 `.300 Magnum`
     - `Crossbow`：`10` 支
   - 所有地面与空投新枪刷新时均保持**空仓（`ammo = Some(0)`）+ 相邻/同箱配弹**。

---

## 五、10 款新武器初始数值配置（新增 10 份 `config/weapons/<group>-<id>.json`）

> 数值已基于现有手调基线（`Carbine` 伤15/射速0.11s、`V-9` 伤13/射速0.07s、`Shotgun` 9×8、`Rifle` 伤95、`Frost` 伤160）对齐平衡。请在 `Tuning::default()` 中确保所有新增目录枪械同样通过 `GunSettings::factory(Gun::Catalog(i))` 读取各自 JSON。

| 配置文件 | damage | cap | pellets | 射速模式 | auto / burst / single 间隔(s) | range | speed | reload(s) | spread | recoil | shake | aim_time | aim_look | weight |
| :--- | :---: | :---: | :---: | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `shotguns-s686.json` | 11 | 2 | 8 | 仅单发 | single `0.22` | 285 | 880 | 1.55 | 17.5 | 6.4 | 1.45 | 0.28 | 0 | 1.10 |
| `shotguns-s12k.json` | 8 | 5 | 8 | 仅单发 | single `0.28` | 265 | 840 | 1.65 | 22.0 | 6.8 | 1.55 | 0.34 | 0 | 1.25 |
| `rifles-akm.json` | 19 | 30 | 1 | 全自动/单发 | auto `0.125` / single `0.12` | 440 | 1320 | 1.45 | 0.80 | 6.2 | 0.68 | 0.42 | 0 | 1.12 |
| `rifles-m16a4.json` | 16 | 30 | 1 | **三连发/单发** | burst `0.22` (spacing `0.055`) / single `0.095` | 490 | 1650 | 1.22 | 0.38 | 3.8 | 0.44 | 0.36 | 30 | 1.00 |
| `rifles-groza.json` | 20 | 30 | 1 | 全自动/单发 | auto `0.092` / single `0.10` | 430 | 1380 | 1.28 | 0.65 | 5.0 | 0.56 | 0.34 | 0 | 0.95 |
| `smgs-pp19_bizon.json` | 12 | 53 | 1 | 全自动/单发 | auto `0.088` / single `0.09` | 350 | 820 | 1.48 | 1.80 | 2.1 | 0.26 | 0.30 | 0 | 0.80 |
| `smgs-mp5.json` | 13 | 30 | 1 | 全自动/三连/单发 | auto `0.076` / burst `0.19` (`0.045`) / single `0.08` | 385 | 900 | 1.08 | 1.35 | 1.95 | 0.24 | 0.27 | 0 | 0.76 |
| `dmrs-mini_14.json` | 34 | 20 | 1 | 仅单发 | single `0.18` | 760 | 2800 | 1.45 | 0.22 | 4.2 | 0.48 | 0.48 | 110 | 1.35 |
| `dmrs-slr.json` | 46 | 10 | 1 | 仅单发 | single `0.24` | 820 | 2500 | 1.65 | 0.20 | 6.5 | 0.72 | 0.56 | 130 | 1.50 |
| `dmrs-mk14.json` | 52 | 10 | 1 | **全自动/单发** | auto `0.135` / single `0.22` | 880 | 2700 | 1.70 | 0.18 | 7.1 | 0.78 | 0.54 | 145 | 1.55 |

- 其余扩散/曲线字段（`idle/walk/run/aim_idle/aim_walk/air_spread/damage_curve`）按对应枪种参考现有 `shotgun.json` / `carbine.json` / `smgs-v9.json` / `snipers-sniper.json` 合理配置（DMR 远距衰减平缓、霰弹中远距快速衰减、SMG 近战零衰减远距明显衰减）。

---

## 六、差异化默认配件白名单（支持开发者面板自由修改）

> **实现关键点**：`src/weapon_settings.rs` 中 `default_attachment_slots(kind)` 对所有热兵器仍须返回 `[true; 6]`（仅冷兵器 `[false; 6]`），以确保 `allows()` 不会把关闭的槽位写死锁死！
> 差异化默认规则应通过初始化 `attachment_slots` 与 `masks` 实现（如新增 `initial_attachment_slots(kind)` 和 `initial_attachment_mask(kind)`，在 `WeaponProfiles::default()` 与 `reset_parts()` 中使用），从而做到：**默认严格遵守真枪差异化白名单，且玩家在开发者面板里可以随时重新勾选解锁或重置恢复默认！**

| 武器 | 枪口 Muzzle | 握把 Foregrip | 瞄具 Optic | 弹匣 Magazine | 枪托 Stock | 下挂 Tactical |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **S686** | 仅 `Choke` | 禁 | `RedDot, Scope2` | 禁 | `Stock, LightStock` | 禁 |
| **S12K** | `Choke, FlashHider, MuzzleBrake, Suppressor` | 禁 | `RedDot, Scope2, Scope4` | `Extended, Quick` | `Stock, LightStock` | `Laser` |
| **AKM** | `MuzzleBrake, FlashHider, Suppressor` | 禁 | `RedDot, Scope2, Scope4` | `Extended, Quick` | `Stock, LightStock` | `Laser` |
| **M16A4** | `MuzzleBrake, FlashHider, Suppressor` | 全开（3种） | `RedDot, Scope2, Scope4` | `Extended, Quick` | `Stock, LightStock` | `Laser` |
| **Groza** | 仅 `Suppressor` | 禁（自带前握把） | `RedDot, Scope2, Scope4` | `Extended, Quick` | 禁（无托） | `Laser` |
| **PP-19 Bizon** | `MuzzleBrake, FlashHider, Suppressor` | 禁 | `RedDot, Scope2` | 禁（自带53发弹筒） | 禁 | `Laser` |
| **MP5** | `MuzzleBrake, FlashHider, Suppressor` | 全开（3种） | `RedDot, Scope2, Scope4` | `Extended, Quick` | `Stock, LightStock` | `Laser` |
| **Mini 14** | `MuzzleBrake, FlashHider, Suppressor` | 禁 | 全开（含 `Scope8`） | `Extended, Quick` | 禁 | `Laser` |
| **SLR** | `MuzzleBrake, FlashHider, Suppressor` | 禁 | 全开（含 `Scope8`） | `Extended, Quick` | `Stock, LightStock` | `Laser` |
| **Mk14** | `MuzzleBrake, FlashHider, Suppressor` | 禁（自带脚架） | 全开（含 `Scope8`） | `Extended, Quick` | `Stock, LightStock` | `Laser` |

---

## 七、`src/weapon_art.rs` 6 槽动态装枪挂载点（像素级已验收）

即使某些槽位默认关闭，玩家在开发者面板解锁后也能正常装枪渲染，因此**10 把枪的 6 个挂载点坐标必须全部按以下已视觉验收坐标写入 `mounts()`**（顺序 `[Muzzle, Foregrip, Optic, Magazine, Stock, Tactical]`）：

| 武器 | Muzzle | Foregrip | Optic | Magazine | Stock | Tactical | 折叠规则 (`fold_iron_sights` / 握把) | 贴图变体 (`mounted_part`) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :--- | :--- |
| `S686` | `(33, 2)` | `(20, 7)` | `(18, 3)` | `(13, 4)` | `(0, 4)` | `(27, 5)` | 装镜折 `(15..=16, 1), (31..=32, 1)` | `Shotgun` 弹匣/4x + `Catalog2` 紧凑镭射 |
| `S12K` | `(32, 1)` | `(21, 5)` | `(17, 2)` | `(18, 9)` | `(0, 2)` | `(26, 3)` | 装镜折 `(30..=31, 0)` | `Shotgun` 4x + `Carbine` 枪托/镭射 |
| `Akm` | `(31, 2)` | `(21, 5)` | `(15, 2)` | `(19, 9)` | `(0, 3)` | `(25, 3)` | 装镜折 `(26..=27, 0)` | 默认步枪件 + `Carbine` 镭射 |
| `M16A4` | `(31, 3)` | `(21, 6)` | `(13, 4)` | `(16, 9)` | `(0, 3)` | `(25, 4)` | **装镜拆提把 `(7..=17, 0..=2)` + 压低准星 `(24..=26, 0..=1)`** | 默认步枪件 + `Carbine` 镭射 |
| `Groza` | `(30, 4)` | `(25, 6)` | `(18, 1)` | `(8, 11)` | `(0, 4)` | `(25, 3)` | **保留提把不折；若装自定义握把则擦除原厂前握把 `(25..=29, 7..=11)`** | `Carbine` 4x/8x + `Catalog2` 紧凑镭射 |
| `Pp19Bizon` | `(27, 2)` | `(21, 9)` | `(15, 2)` | `(15, 7)` | `(0, 2)` | `(23, 3)` | 装镜折 `(24..=25, 0)` | `Catalog2` 红点/镭射 + `Shotgun` 侧带弹匣 + `Carbine` 枪托/4x/8x |
| `Mp5` | `(25, 2)` | `(21, 5)` | `(15, 2)` | `(19, 9)` | `(0, 2)` | `(22, 3)` | 装镜折 `(10..=11, 0), (20..=21, 0)` | `Catalog2` 红点/弹匣/细长托/镭射 + `Carbine` 4x/8x |
| `Mini14` | `(33, 2)` | `(22, 6)` | `(17, 3)` | `(16, 8)` | `(0, 3)` | `(27, 4)` | 装镜折 `(12..=16, 1), (30..=31, 1)` | 默认步枪/狙击件 + `Carbine` 镭射 |
| `Slr` | `(36, 2)` | `(23, 5)` | `(17, 2)` | `(16, 8)` | `(0, 2)` | `(28, 3)` | 装镜折 `(17..=19, 0), (31..=32, 0)` | 默认步枪/狙击件 + `Rifle` 镭射 |
| `Mk14` | `(37, 1)` | `(22, 4)` | `(18, 1)` | `(18, 8)` | `(0, 2)` | `(30, 2)` | 装镜折 `(34..=35, 0)`，保留折叠两脚架 | 默认步枪/狙击件 + `Carbine` 镭射 |

> **握持锚点 `FirearmAsset::grip()` 与枪口发射点**：请核对 10 把新枪的持枪握把锚点、360° 射击枪口出弹点（含装补偿器/消音器/收束器后向前延伸）以及武器图鉴/大厅角色持枪显示，确保全部通过现有 `weapon_art` 相关断言（如枪口对齐、轮廓裁切、不越界）。

---

## 八、训练场军械库与联机协议 v26

1. **训练场 20 把武器双排摆放（`src/authority.rs::build_training_racks`）**：
   - 原代码单排 `76.0 + i * 60.0` 仅适配 10 把武器；20 把武器必须改为**清晰两排（每排 10 把）**，例如：
     - 第 1 排（`i < 10`）：`vec2(76.0 + (i % 10) as f32 * 60.0, 72.0)`
     - 第 2 排（`i >= 10`）：`vec2(76.0 + (i % 10) as f32 * 60.0, 108.0)`
     - 下方弹药/护甲/背包行相应下移至 `y = 152.0`（或根据 Room 0 可通行区域实测确认无碰撞阻挡、所有 20 把武器均可直接走近拾取）。
   - 同时检查 `src/arena.rs::bench_position` 与 `src/training.rs`（旧/经典训练场测试与兼容路径）在 20 把武器下不越界、不重叠。
2. **联机协议升级至 `v26`**：
   - `src/net/protocol.rs` 中将 `PROTOCOL_VERSION` 升级至 `26`；
   - `src/authority.rs` 的版本错误回包同时兼容拒绝 `23 | 24 | 25` 并提示升级至 `v26`；
   - `src/net/client.rs` 提示文案同步更新为 `v26`。

---

## 九、自动化验收与提交要求

完成后请执行并记录以下验收结果至 `docs/tasks/REPORT_NEW_WEAPONS_10.md`：

1. **配置红线自检**：对 `config/combat.json`、`config/attachments.json` 与 8 份旧 `config/weapons/*.json` 逐一确认零改动。
2. **全量编译检查**：
   - `cargo check --bin lantern-below`
   - `cargo check --no-default-features --features server --bin lantern-server`
   - `cargo build --release --bin lantern-below`
   - `cargo build --release --no-default-features --features server --bin lantern-server`
3. **定向与新增单元测试（全部通过）**：
   - **枚举与配置兼容**：断言旧 10 把武器序号 `0..=9` 不变、新 10 把追加在 `10..=19`、`WeaponKind::ALL.len() == 20`；旧版 profile JSON 加载自动补全 10 把新枪。
   - **差异化配件白名单 + 开发者解锁**：逐把断言默认 `allows()` 符合第六节表格（如 `S686` 仅收束器/低倍/托、`Groza` 仅消音/禁握把托、`M16A4` 三连发无全自动、`Mk14` 支持全自动与 8 倍镜），并断言 `select_parts` 可在开发者面板重新解锁被默认禁用的槽位，`reset_parts` 可恢复默认。
   - **空投池与地面隔离**：128 种子生存模式测试断言地面可刷出全部 8 把非空投新枪 + 正确跟枪弹，且地面 **0 把** `Frost / Groza / Mk14`；空投池多次抽取覆盖全部 3 把空投武器（`Frost / Groza / Mk14`）及对应配弹（20 / 60 / 40）。
   - **多弹丸新霰弹实弹验证**：验证 `S686`（2发、0.22s双连发、8弹丸）与 `S12K`（5发、8弹丸、支持扩容与消音/收束器）射击、换弹、收束器扩散缩减与障碍破坏均正常。
   - **6 槽动态装枪合成**：验证 20 把武器 × 全部配件在 `weapon_art` 合成无越界 panic，且 `M16A4` 装镜折叠提把、`Groza` 装握把折叠原厂前握把生效。
   - **训练场与联机 v26**：验证训练场军械库 20 把武器全部落在可通行坐标、无重叠、可拾取；验证 v26 协议拒绝 v25 并完成空投/新武器快照 UDP 回环。
4. **分支与推送**：将所有改动与验收报告提交并推送至 `feature/new-weapons-10-v26-20261229`，不要合并到其他分支或强推。
