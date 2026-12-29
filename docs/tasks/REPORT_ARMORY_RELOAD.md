# 三图配套枪械手感与真实联机回归

## 为什么要改

1440×810、1 倍视距逐帧对照，旧版 AKM 换弹时原弹匣还在，旁边又多出一块灰色长方形。野牛的横置弹筒和后置弹匣的 Groza 都套用同一个通用动作。原来只有卡宾和 V-9 会实际卸掉弹匣，扩容底板也不会跟着出来。双管猎枪会掉出同一块灰色弹匣。这些问题在背包静态预览中看不出来。

## 交互与范围

* 按原换弹键。卡宾、V-9、AKM、M16A4、Groza、Mini14、Mk14、SLR、MP5、野牛、S12K、Frost 共 12 种武器按枪身套口分层，弹匣从原位置卸下、翻转和插回。快换或扩容底板随旧弹匣抛出，换件不影响地上已经掉落的弹匣。Frost 还有余弹时仍逐发装，不拆弹匣。重新对齐四款枪的前握把，避免换弹孔被覆盖。
* S686 上下管围绕铰链打开，显示弹壳和装入动作，合拢后恢复原像素轮廓。折管中显示至多两颗待装弹，抛壳为一次换弹的视觉提示，并不逐一统计空壳。其他枪保留对应装填方式。
* 复看初版时，枪托和子弹会压住面部。改为仅在换弹期间稍向外、向下收枪，统一按人物皮肤、持枪手、实际朝向算握点。保留所有原配置、伤害、弹量、散布、开火、换弹计时、准星和协议。服务端继续发送武器、握姿、配件和换弹阶段，客户端绘制，抛落件不参与拾取或判定。未在公网逐像素对比远端角色。
* 后续优先把枪架直接拾取、背包换件、瞄具遮挡和在墙边换弹的可读性放入同一套实景复核。

## 测试

* 船型版生成的旧测试程序单跑 `sight_udp_matrix`，15.50 秒后在 S686 实际 8 颗、期望 1 颗失败，退出 101。精确按配置核对每一发、每条终点和首帧本地预测后，下一项在指定 Groza 时实际得到默认卡宾。原测试只会在测试线程投放 Frost。按正式空投枪名单给测试玩家部署后发放指定武器。保留所有选枪校验和正式空投限制。测试变更 [a728987](https://github.com/FyoYi/lantern-below/commit/a7289872fa1c45a139fdd290b0678ea8fcd12acb)，不改生产逻辑。
* `cargo test --lib --no-run` 编译后复制同一测试程序至隔离目录执行 `gun-expanded.exe sight_udp_matrix ballistic_udp sight_projection_matrix authority::parity_wire_fire_and_anonymous_laser server_authoritative_magazines_shells_and_bolts_spend_only_their_caliber server_authoritative_offline_cadence_and_empty_magazine --nocapture --test-threads=1`，6/6，102.26 秒，退出 0。17 种远程武器分别跑 LAN、独服，共 34 个真人席 UDP 回环二人加一观战场景。沿用原测试的无散布测量夹具，不写回配置。预测最大横向误差 0，权威最大 0.00005627 px。另有 920 条射线最大 0.00003052 px。此项是传输、弹道和命中核对，非屏幕像素误差。
* `cargo test --lib -- weapon_art:: carbine:: attachment_ carbine_reload_ reload_training_ gun_lab_humans gun_lab_client gun_lab_seven frost_training_magnum_reload frost_ammo_sprites aim_wall_hit_and_training_targets vertical_grip_and_muzzle_brake_stack server_authoritative_magazines_shells_and_bolts_spend_only_their_caliber radial_ads_reaches_all_edges new_weapons_10_catalog_whitelists_airdrop_and_racks water_shallow_no_run_jump_into_deep_restore_weapon_and_muzzle_attachments sight_projection_matrix storm_damage_preserves_med_and_reload --nocapture --test-threads=1`，40/40，退出 0，6.52 秒。覆盖 12 款 × 3 种弹匣状态 × 4 组握把逐像素复原，另按每 5° 校验 2592 组入位、抛出和翻转，13 款空仓训练场实弹换弹、备弹扣除、瞄具、涉水、换件和原有弹道。另复测医疗版 B 30/30、A 18/18，退出 0。
* `cargo build --release --features review --example arms_review` 用于出图。`cargo check --bin lantern-below`、`cargo check --no-default-features --features server --bin lantern-server` 及相同两种目标 `cargo build --release` 均退出 0。

## 实拍

根目录 `C:/Users/Fyoyi/AppData/Roaming/orca/chat-scratch/5ba1e53035451374c2bfc4d56f9eea02/coast/guns`。隔离隐藏桌面、无声音、正式训练场渲染，初始在练习场赋予当前武器和 20 发对应口径的背包弹，后续 60 Hz 走实际 Controls 输入。第 18 步尝试安装允许的配件，第 60 步扣扳机，第 88 步请求换弹，第 330 步拆件。装拆直接调用正式背包接口，非鼠标手拖。仅用于视觉对比，未跑竞技 Bot。

* `base` 与 `forward` 各 162 张原帧，含裸枪、已装、背包、开火、换弹、左向、拆件。两份 trace.csv 逐字节一致，记录相同步的弹量、配件与进度。最早 before 组沿用默认备弹，只能给三款枪换弹，不作同口径对照。
* `reload-pairs.png` 同机位裁切对照，每枪上旧下新。`film/arsenal.mp4` 为 AKM、Groza、S686、野牛四段独立连续录制顺接，每段 6 秒、15 帧/秒、无声，Groza 向左。另存 `film/proof.png` 为视频抽帧核查。`udpbaseline`、`matrix`、`expanded`、`drill` 是三轮诊断和枪械专项日志。

## 独服枪械切换目录的旧失败

追加运行 `server_authoritative_weapon_catalog_switch_and_ammo` 时，旧断言认为普通枪池只排除 Frost。这与十枪版已经冻结的 `new_weapons_10_catalog_whitelists_airdrop_and_racks` 冲突。用 git archive 隔离的 ce54ddb6 同一测试二进制选这两项，1/2，退出 101，见 `coast/weapons-ce54`，当前版本修复前同样失败。现在用显式三把名单 Frost、Groza、Mk14，逐把断言是否在空投白名单，并对普通池断言恰有一份或零份。20 把都继续进行线上编号、挂件、切枪、余弹和备弹检查，没有改变普通池、空投或任何枪械参数。

`coast/offerfix38` 同批 10/10 通过，1.81 秒。另跑 `sight_ game::tests::a_pillar shotgun_pellets_spread weapon_art:: attachment game::tests::carbine_reload game::tests::reload_training` 27/27，70.09 秒。单独运行 `play_trace::udp::ballistic_udp loot_cache_loopback grass_loopback` 3/3，68.56 秒，均退出 0。UDP 弹道覆盖本机回环、延迟、丢包和短时断流，只有真人协议席与观战席。
