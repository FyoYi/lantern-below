# 苍溟群岛接入验收

## 基线与红线

工作区仅使用 feature/archipelago-map-20261229。先执行 `git fetch origin integration/weapons-10-archipelago-base-20261229`、`git rev-parse FETCH_HEAD HEAD` 和 `git ls-remote origin refs/heads/integration/weapons-10-archipelago-base-20261229`，三者均为 `3e8bb558b42dfd8da428b609fd80ef66764fbf9f`。首次编辑前从这个 SHA 创建目标分支。未合并其他历史。

- `git diff --exit-code 3e8bb558b42dfd8da428b609fd80ef66764fbf9f -- config src/editor/valley384.txt` 返回 0。config 下 21 个文件含 18 份武器 JSON 均无差异。CapsLock 与角色名未改。
- `Copy-Item docs/tasks/archipelago/archipelago384.txt src/editor/` 后用 Python read_bytes 直接比较及 Get-FileHash 双重校验。工作树两份文件的 SHA-256 同为 `b1c7f65adf1abe93c1c40a9a5fbb04802a1d9cd8d8e90dca1e0c466321c7bf57`。Git 规范化换行后的 blob 同为 `25acb964487eefd7533e034f0b940e4b4f76123d`。384 行每行 384 格，W 72,259、~ 26,187、D 7,607，未修补任何格。
- 通过 include_str! 编译期嵌入原始 archipelago_meta.json，首次访问时只解析一次。64 栋房屋、10 个地标、32 个点逐项沿用原始顺序和数值。32 点材质为 18 g、4 r、4 s、3 u、3 木板。

## 实现与审计

按 `rg -n '384|delta::|Ruin::Delta|Self::Delta|雾汀河谷|Mist Valley|in_snow|y < 74' src examples tests -g '*.rs'` 复查。Board::survey 仅检查尺寸及 (4,3) 的 Boundary。具体材质、树根、障碍耐久、木地板、掩蔽、水深、潜水、脚步、门窗与绘制使用当前图。保留旧尺寸存档分支、河谷专属渡口、雪地、南岸装饰和布防编辑器。战术缓存包含地图身份。对称竞技场测试仍检查原四张镜像图，调查图单独验证 BFS 与出生点。两图共享碰撞、火焰、水战、空投与权威快照逻辑。

单人和房主在生存卡左侧点击缩略图或换图，右侧切模式。房主也可在地图与高级规则中切换。生存房间保留换图结果，调整队伍及开局不重置。原 RLE 的零长度扩展增加群岛标记，河谷标记不变。旧 v26 只认可河谷标记，无法恢复群岛，因此双方升级 v27，保留旧版拒绝提示。房间目录在生存模式下用 custom 表示选用群岛。

每局从元数据池打乱取 18 处并加入两处可达的外围房屋中心作富矿，打乱后提供 20 个部署点。避让守卫时再次检查干地和可达性。决赛中心须无水且留有 1.5 格碰撞净空，周围 11×11 至少 80 格可行干地，256 次未中回退到潮汐灯塔岛 (184,174)。空投同时检查当前圈、下一圈、水域、碰撞、建筑边界与路径，群岛随机探测 4096 次后可遍历下一圈。每个地标随机生成一处干地巡逻区，10 名守卫不读取河谷自定义方案。

## 验收命令

Windows x86_64-pc-windows-gnu。APPDATA、LOCALAPPDATA、TEMP、TMP、LIBRARY_PATH 指向当前工作区 target/qa。预热发现本机 GCC 缺少独立 libgcc_eh.a，按仓库既有办法在该目录放置 INPUT(-lgcc) 链接脚本。RUST_MIN_STACK=67108864，CARGO_PROFILE_TEST_OPT_LEVEL=1。未改系统工具链。

| 命令 | 数量 | 退出码 |
| --- | ---: | ---: |
| `cargo check --bin lantern-below` | 1 | 0 |
| `cargo check --no-default-features --features server --bin lantern-server` | 1 | 0 |
| `cargo build --release --bin lantern-below` | 1 | 0 |
| `cargo build --release --no-default-features --features server --bin lantern-server` | 1 | 0 |

```text
cargo test --lib -- archipelago_ multiplayer_training_camp_and_survival_squad_start ruins_geometry valley_thumbnail valley_coast_and_density parity_wood_grows_reopens_and_expires_in_waves survival_geometry supply_stages_and_contents supply_two_seats_compete valley_private_warning_and_furniture_snapshot new_weapons_10_catalog_whitelists_airdrop_and_racks weapon_art::parity_raster_vs_launch unified_play_motion_requires_matching_wire_versions --nocapture --test-threads=1
```

共 18 项，退出码 0，18 通过、0 失败、0 忽略。未运行无筛选全套测试。

| 分组 | 数量 | 实测 |
| --- | ---: | --- |
| archipelago_topology | 1 | 两图标识、完整几何识别、RLE 与 CustomMap 往返一致。开门后 BFS 到达 132,501 个可走格，不可达 0。64 栋可达、179 门、255 窗，北部无雪。独立扫描确认每栋外框匹配且至少一扇门。 |
| archipelago_survival | 1 | 种子 0–31，交替单机与权威标记，2,048 栋次逐栋验证面积分档、零三级甲、空仓配套弹药、8 把新增地面枪均出现、Frost/Groza/Mk14 地面零出现。每局 20 点含 2 富矿，玩家和 10 守卫实际落地无水可达。决赛中心净空及邻域检查通过。1–4 阶段共 128 次调度、137 箱，全部在双圈内、建筑外干地，验证降落、六件物资、逐件拾取、熄烟及序列化。 |
| archipelago_snapshot、archipelago_udp_switch | 2 | 第 179 扇门打开及第 255 扇窗破碎后权威快照索引正确，真实回环 UDP 分片重组验证空投和拾取同步。LAN 与独服各两名真人席，群岛→河谷→群岛，调整双排后开局，两端收到同图、20 出生点、179 门、首航和按权限可见的守卫状态。 |
| archipelago_bridge_fire、archipelago_human_presets | 2 | (264,183) 木桥燃烧弹仿真，3 秒后最远火点至少 128 像素且不超过两倍半径。团竞、占点分别测试 2/8/16/32 真人席部署。 |
| 任务书指定回归 | 6 | survival_geometry 覆盖河谷 128 局、7,168 栋次。supply_stages_and_contents、supply_two_seats_compete、valley_private_warning_and_furniture_snapshot、new_weapons_10_catalog_whitelists_airdrop_and_racks、weapon_art::parity_raster_vs_launch 均通过。 |
| 其他回归 | 6 | multiplayer_training_camp_and_survival_squad_start、ruins_geometry、valley_thumbnail、valley_coast_and_density、parity_wood_grows_reopens_and_expires_in_waves、unified_play_motion_requires_matching_wire_versions 均通过。 |

首次开箱测试未将角色移动到箱旁，修正测试位置后保留拾取断言。扩展部署检查发现避让守卫可能落在可通过的树根边缘格，已在最终部署搜索中要求群岛 BFS 可达。补齐富矿点坐标转换的 board::cell 限定后复验双端编译。

### 单列基线对照

额外执行 `cargo test --lib -- ruins_human_rounds --test-threads=1`。开发分支 1 项失败，退出码 101。用 `git archive --output=target/base.tar 3e8bb558b42dfd8da428b609fd80ef66764fbf9f` 的原始内容解至当前工作区 target/base，在同一环境执行同一命令。原提交同样 1 项失败，退出码 101。两边均在 `src/editor/combat.rs` 的部署坐标相等断言失败，原提交第 9335 行、开发分支第 9364 行，实测 `Vec2(1872.0, 11888.0)`，期望 `Vec2(9552.0, 9488.0)`，分别对应河谷预设的 (58,371) 和 (298,296)。

开发分支保留原断言和河谷的安全重生逻辑。群岛另有真人席预设部署测试，避免前面的河谷失败遮蔽群岛结果。

## 正式渲染

`cargo build --features review --example archipelago_review` 与采集进程均退出 0。在 Windows 独立非交互桌面运行该示例。使用正式大厅 stage、房间 review 和 draw_match 渲染至 1440×810，逻辑画布 480×270，简体中文。单人直接设定选图状态，房间使用四位玩家的本地大厅快照。局内种子 137，关闭玩家迷雾，定位相机和角色，局内时钟设为 96 秒。未对 PNG 二次绘制。

截图目录为 `C:\Users\Fyoyi\AppData\Roaming\orca\chat-scratch\5ba1e53035451374c2bfc4d56f9eea02\`。

| 文件 | 画面 |
| --- | --- |
| solo-valley.png、solo-islands.png | 单人两图 |
| room-valley.png、room-islands.png、room-rules.png | 房主两图和高级配置 |
| deploy.png、map.png | 部署与群岛全图 |
| village.png、shore.png、north.png | 浮木水上村 (264,183)、栈道 (286,177)、北礁船坞 (186,60) |

## 边界

仅验证本机 UDP 回环的 LAN 和独服逻辑，未做跨设备、公网、丢包压力或整场真人实战。未人工听音、未进行额外竞技 Bot 对局。守卫编辑器仍只编辑河谷。未部署、未发 PR。
