# v23 游戏截图目录

[Hydrogen 胸前缺口修复及原图对照](HYDROGEN.md)

30 个场景各两张。中文取 1440 × 810，英文取 960 × 540。点击尺寸查看原始 PNG。[文件哈希和像素差异](logs/images.txt) · [SHA-256 清单](images/images-sha256.txt) · [重渲染说明](MEMORY.md)

| 场景 | 中文设置 | 英文设置 |
|---|---|---|
| 河岸营地大厅 | [1440 × 810](images/valley-3.png) | [960 × 540](images/valley-2.png) |
| 营地待机对比帧 | [1440 × 810](images/valley-motion-3.png) | [960 × 540](images/valley-motion-2.png) |
| 自定义对战灰烬窑 | [1440 × 810](images/kiln-3.png) | [960 × 540](images/kiln-2.png) |
| 综合训练基地 | [1440 × 810](images/base-3.png) | [960 × 540](images/base-2.png) |
| 模式卡和地形预览 | [1440 × 810](images/modes-3.png) | [960 × 540](images/modes-2.png) |
| 多人入口与快速加入 | [1440 × 810](images/multi-3.png) | [960 × 540](images/multi-2.png) |
| 角色选择与昵称 | [1440 × 810](images/character-3.png) | [960 × 540](images/character-2.png) |
| 跑动预览 | [1440 × 810](images/run-3.png) | [960 × 540](images/run-2.png) |
| 持枪预览 | [1440 × 810](images/armed-3.png) | [960 × 540](images/armed-2.png) |
| 公网与局域网浏览器 | [1440 × 810](images/browser-3.png) | [960 × 540](images/browser-2.png) |
| 局域网浏览器 | [1440 × 810](images/lan-3.png) | [960 × 540](images/lan-2.png) |
| 四人站台 | [1440 × 810](images/room-3.png) | [960 × 540](images/room-2.png) |
| 站台动态对比帧 | [1440 × 810](images/room-motion-3.png) | [960 × 540](images/room-motion-2.png) |
| 满房与展开席位 | [1440 × 810](images/drawer-3.png) | [960 × 540](images/drawer-2.png) |
| 房主地图和规则 | [1440 × 810](images/rules-3.png) | [960 × 540](images/rules-2.png) |
| 本地配置与守卫摘要 | [1440 × 810](images/local-3.png) | [960 × 540](images/local-2.png) |
| 离线商店与守卫摘要 | [1440 × 810](images/store-3.png) | [960 × 540](images/store-2.png) |
| 驻地和巡逻组列表 | [1440 × 810](images/groups-3.png) | [960 × 540](images/groups-2.png) |
| 本组成员与选中项 | [1440 × 810](images/members-3.png) | [960 × 540](images/members-2.png) |
| 四人驻地与凹多边形 | [1440 × 810](images/zone-3.png) | [960 × 540](images/zone-2.png) |
| 两条相邻巡逻路线 | [1440 × 810](images/routes-3.png) | [960 × 540](images/routes-2.png) |
| 二十秒落点盲选 | [1440 × 810](images/deploy-3.png) | [960 × 540](images/deploy-2.png) |
| 受击后三人组报点 | [1440 × 810](images/report-3.png) | [960 × 540](images/report-2.png) |
| 失去视野后的治疗 | [1440 × 810](images/medical-3.png) | [960 × 540](images/medical-2.png) |
| 失去视野后的投掷 | [1440 × 810](images/throw-3.png) | [960 × 540](images/throw-2.png) |
| 图鉴与六槽配件 | [1440 × 810](images/codex-3.png) | [960 × 540](images/codex-2.png) |
| 地图存档 | [1440 × 810](images/maps-3.png) | [960 × 540](images/maps-2.png) |
| 操作说明 | [1440 × 810](images/guide-3.png) | [960 × 540](images/guide-2.png) |
| 系统设置 | [1440 × 810](images/settings-3.png) | [960 × 540](images/settings-2.png) |
| 生涯战绩 | [1440 × 810](images/stats-3.png) | [960 × 540](images/stats-2.png) |

## 取景说明

- 由 examples/review23.rs 在隔离桌面创建 Macroquad render target。使用游戏内菜单、房间、商店、地图与 draw_match 绘制，逐帧直接导出。未拼贴或后期修改。
- 大厅和多人站台取 0.10 秒和 1.69 秒。对照眨眼、发梢、衣摆、身体起伏、角色站位、灯光及环境粒子。角色页另有跑动与持枪帧。
- 浏览器和站台的昵称、房号与名单是离线展示数据。商店用本地构造的 schema 2 条目。网络验证见 logs 内的独服和 LAN 记录。驻地和巡逻路线使用示例配置，路线图另加一组以显示选中与未选中的差异。
- 实战图手动布置三名巡逻守卫和玩家，为观察打开去雾。对第一人调用实际受击逻辑后执行模拟步，报点帧断言 radio。医疗及投掷场景以潜水状态制造失去视野条件，分别断言治疗读条和飞行物或烟雾存在。三图是独立复现，不是一次自然对局的连续录像。
