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
