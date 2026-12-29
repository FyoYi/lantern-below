# 落地搜物与换装

## 同机位检查

三段飞抵物资屋的实拍里，紧贴枪与子弹时只显示 F，手中 0/30 也无法区分正在换弹或尚未按键。现在门、取回投掷的武器、箱子和地上物资使用同一交互选择逻辑。提示显示枪名和口径、弹药种类和堆叠数量，按当前绑定显示交互和背包键。死亡箱与空投按实际来源分别提示，不提前公开内容。艇上或可登快艇时让出交互提示。右下角新增手持枪名、口径与射击模式，在空仓、无备弹、装填中分别显示当前换弹键、缺弹提示与真实进度。枪械参数和输入逻辑保留。

`coast/quicklook/compare.mp4` 和 `compare.png` 为原版在左、新版在右，同一群岛吊脚屋，15.4 秒开始。使用 Release 的 `archipelago_review`、静默独立桌面、60Hz 游戏控制、960×540 及 15fps，无音轨。按 `REPORT_DROP_NAVIGATION.md` 的物资屋路线，`quicklook/movie-airlift-supply-{islands,valley,frost}.mp4` 为完整三次进屋搜物。与 `expedition` 下同名路线的 `positions.csv` 逐字节相同。

|地图|落地帧|取得枪弹帧|装填结果|
|---|---:|---:|---|
|苍溟群岛|717|1057|Mini 14，20|
|雾汀河谷|1578|1921|MP5，30|
|霜镜雪原|1298|1549|SLR，10|

## 死亡箱回归

`cache_pickup_two_humans` 在本轮拾取改造前的 a5b801a 与改造后都失败，见 `cache-before` 与 `pickcheck`，退出 101，也见早先的 `REPORT_LOOT_AND_AIRDROP.md`。自动升级护甲和背包时旧装备占用了背包，容量不足时还能阻止换甲。现在死亡箱原位接回旧装备，保持死亡批次和原耐久，发新物品编号，其他人重放旧请求拿不到替换物。普通地面、空投、手动拖放沿用原规则。用满包再换甲、重复请求、空投和地面对照验证。保留原测试断言并追加同批次及第二席未收到旧请求物品的检查。

`cargo test --lib --no-run` 的测试程序执行以下参数，日志 `coast/cacheid`，24/24，退出 0，用时 1.53 秒。

```
survival_pickup_ cache_exchange_keeps_identity_and_full_bag cache_pickup_two_humans inventory:: game::parity_tests::inventory_audio_and_damage attachment_training_launch_reload_sound_and_detach pubg_inventory_capacity_store_equip_and_drop_to_ground reload_training_layers_follow_socket frost_training_magnum_reload cache_death_during_actions backpack_downgrade_spills_excess_weight_cleanly base_capacity_and_backpack_tiers_control_weight_storage landscapes_walk_off server_authoritative_partial_pickup_and_seat_reuse supply_two_seats_compete supply_stages_and_contents training_spear_throw_empties_hands_and_lands_as_a_timed_pickup a_ground_carbine_can_be_recovered_with_its_remaining_ammo --test-threads=1 --nocapture
```

`cargo check --bin lantern-below`、`cargo check --no-default-features --features server --bin lantern-server`、`cargo build --release --bin lantern-below`、`cargo build --release --no-default-features --features server --bin lantern-server` 均退出 0，用时依次 5.03、9.30、60、31.88 秒。录像为单机输入回放，HUD 只根据已收到的状态预测，网络中其他人可抢先拾取。

## 按同一航线复测联机

`cargo test --lib -- airlift_udp_house_pickup --nocapture --test-threads=1` 的测试程序独立运行。日志 `coast/landingnet2`。1/1，306.71 秒，退出 0。测试专用线程固定与影片一样的种子，无地面出生或伪造背包。每种网络各跑三图，房主由机舱飞向目标，第二席保留普通自动离机，第三席观战。每次开门和拾取前从客户端已经收到的快照恢复门、地上物和手持状态，走正式提示选择函数，再发送普通交互键，不指定物品编号。检查目标消失、持枪、备弹、装填及观战手持枪。没有创建图形窗口，不能据此判断公网延迟下客户端读数滞后。

|地图|种子|落地秒|提示的枪、弹编号|完成装填秒|枪内 / 剩余|
|---|---:|---:|---|---:|---:|
|苍溟群岛|161|11.95|136 / 137|19.47|20 / 10|
|霜镜雪原|12|21.62|372 / 373|27.87|10 / 20|
|雾汀河谷|3|26.28|330 / 331|33.33|30 / 30|

以上两种房间的对应读数一致。六次首个落地快照到预定格中心距离均为 0。

## 满包换枪与配件回收

在北滩码头放两把带配件的枪作局内对照，先把背包装满、按 F 取无法容纳的 5.56 弹，再走 43 像素到 Mini14。旧版第 120 帧显示红色“背包已满 [Tab] Mini 14”，此时错误提示尚余 0.783 秒。实际第 166 帧按 F 成功从装有 17 发的 AKM 换到 Mini14，装填 3 发，反向再换回来，两把枪的配件与装弹量都保留。

地面枪械提示现在用当前装备副本调用实际换枪规则。图标使用地上这把枪的实际挂件，旁边列明枪名、口径、已知余弹、现有对应备弹、配件和即将放下的武器。不可替换的投掷占位单独提示。其他物资在满包提示计时内重新检查能否叠放或直接穿戴。未打开的箱子不显示内部明细。上方运输机和新手提示在首次录制中重叠，已分行。用户按键、拾取顺序、载重、弹量和配件效果不变。

- `survival_pickup_loaded_exchange` 在三图各用单机与独服权威函数执行 17 种枪械往返，102 组。安装所有候选中允许的扩容、消音、红点、垂直握把和枪托，按实际容量装满，再通过掉落包编解码、交互、放回验证一件不丢、弹数不变、配件不串位和投掷占位。此项是进程内权威测试，UDP 实测另记。与 `survival_pickup_ new_weapons_10_catalog_whitelists_airdrop_and_racks server_authoritative_death_kit_owner_transfer_and_empty_batch server_authoritative_magazines_shells_and_bolts_spend_only_their_caliber server_authoritative_repeated_input_one_shot_one_impact_and_kit_effects server_authoritative_weapon_catalog_switch_and_ammo server_authoritative_partial_pickup_and_seat_reuse cache_pickup_two_humans` 共 10/10，退出 0。
- `coast/exchange-old/exchange/120.png` 与 `coast/exchange-new/exchange/120.png` 同机位，`coast/exchange-new/exchange-english/120.png` 为英文。前后两个 `movie-exchange.mp4` 采用相同脚本，7 秒 960×540、15 fps、无声、Release。第 60、166、302 帧触发交互，第 71 至 153 帧给移动输入。独立测试初始装备、弹药堆和位置均预置，物品转移和后续操作走游戏更新。前后 `audit.txt` 的 SHA256 均为 `37352A06AA298B407E7851A33FF557F998A8550BF273D4C82AD292C958CDCC34`。展示版 `coast/exchange-new/compare.mp4` 为两段原片中心同裁左旧右新。双端 check 11.88 / 4.40 秒，Release 50.42 / 29.72 秒，退出均为 0。

## 门前有物资时的操作（v39）

在随机 LAN 与独服回环第 29 组，独服第二局种子 15163766535457102522 的 5 号测试出生点 (46,205) 落在仅 63 个连通格的房间。两扇门 (44,200)、(47,210) 都在内侧相邻格刷了物资。原测试先按最近武器选再战出生位置，再找 24 像素外且周围 28 像素无物资的开关门位置，因此找不到候选。原日志 lane-random39/29.log。用相同首局种子 4586390174220567272 和再战种子重放，LAN 也同样失败，两个交互点到最近物品均只有 8 像素，见 repro39。

这同时暴露一个实际问题。关门时门的半宽 16 加人物半径 5，人物中心最近只能到 21 像素，原有优先操作门的 18 像素范围在碰撞体内。在内侧正对门时交互会一直选择地上物资，满包时尤其不便。现在生存局贴门外沿 4 像素以内且到门心不超过 25 像素时优先操作门，后退到物资格优先拾取。人在门洞内仍拒绝夹人关门。提示与实际交互共用选择逻辑。其他玩法保留原交互范围，物资位置和数量不动。此变化不增字段、不改报文，客户端与服务端请使用同一交付提交，避免旧 v39 的门口提示和实际选择不同。

保留原 28 像素空场条件及开关门、重复请求、晚加入和再战断言，在选出生点时先检查本轮确有对应通路。另加独立固定回归 `survival_udp_crowded_threshold`，要求原房间、两扇门与两件相邻物资都复现，开关门后角色仍空手、门前物资原位。原种子组合的空门 (362,295) 和拥堵门 (47,210) 均在 LAN、独服与观战端核验，7/7，退出 0，66.76 秒，日志 door39b。仅测试程序支持 `LANTERN_LANE_SEED` 和 `LANTERN_REMATCH_SEED` 分别复现首局与再战。
