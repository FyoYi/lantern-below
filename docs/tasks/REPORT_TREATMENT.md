# 生存模式医疗与守卫回归

## 两条旧失败

沿用船型版 `c46046b49dca0f9a87eb52702f440e70dd015c71`。扩展回归 C 在船型版为 74/76。检查原用药设计和旧改动后，分别修正守卫受击反应和浮点累计，保留原断言及配置。

* `v23_cover_radio_consumption_and_disengage` 中，守卫受击会收到还击指令但仍在读条。现在只在真人对生存守卫造成正伤害时取消守卫本次用药，保留物品。着火也会打断守卫并阻止重启。真人站定时挨枪、受圈伤继续用药，燃烧打断。没有改竞技 Bot。
* `valley_medical_authority` 中，70 点生命以每秒 1 点、每秒 60 步再生，一秒后为 71.00021。改为带误差补偿的加法，逐步恢复，不改变倍率、时间、药品和伤害。满血、死亡和增益耗尽时清空补偿。补偿只在模拟侧保留，不写入存档或快照，读档后的小于一个生命显示单位的浮点尾差不保证逐位一致。

## 复测

* `cargo test --lib -- inventory:: editor::combat::guards:: valley_medical_authority burn_ treatment_ --test-threads=1 --nocapture` 25/25，退出 0，覆盖四档逐步回血、满血封顶、死亡清空、真人挨枪与圈伤、燃烧中断和守卫重启。新增守卫测试第一版没有配巡逻岗位，因此未更新到该守卫。补充显式岗位和存活前置断言后通过。
* 复用 [三图报告](REPORT_SURVIVAL_THREE_LANDSCAPES.md) 的第三条 cargo test 命令，78/78，退出 0，148.54 秒，包含上述两条旧失败与新增两条游戏内回归，真实 UDP 及观战、三图、空投、航运、跳伞均包含在此轮。
* 隔离日志 `C:/Users/Fyoyi/AppData/Roaming/orca/chat-scratch/5ba1e53035451374c2bfc4d56f9eea02/coast/treatment`、同目录 `med-tests2`。
