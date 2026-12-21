# Gemini 小版（Hydrogen）胸前缺口

在 d1173d7ae41f328e077c60c08e68cafc3fb4c583 上复现。四人房 River03 的变化区域为 x 997–1042、y 512–544，闭眼时上沿为 511。两帧其余像素不变。以下对照均为左修前、右修后，按整数倍最近邻放大，原图取自同一场景及动画时间的游戏渲染目标。

![空手 3 倍](hydrogen/compare-character.png)

![四人房 4 倍](hydrogen/compare-room.png)

## 原因与处理

原始 gemini_small_sheet.png 的 40 × 40 待机首帧在 x 27–33、y 27–29 处连续透明，周围留有深色切边。行走、起停和奔跑也有随姿态偏移的缺口。角色页和站台都直接采样该单层图，眨眼只改眼部，武器另画在前方。未发现额外手臂层或运行时挖空遮罩。无法从成品 PNG 判断最早制作时如何造成。

客户端加载 Hydrogen 时用 27 个帧锚点接回深蓝衣袖、浅色袖口和手部。待机、迈步、奔跑使用不同像素形状，与身体一同翻转、缩放、着色和裁切。可见描边使用补齐后的透明度。原始资源和双方命中掩码不变，未更改武器握点、前后顺序或动作时序。另修正单机守卫的显示取图，绘制及观战优先使用布防时已写入的守卫皮肤，原先本地可能回退到角色默认形象。未改规则、配置、快照或协议。

## 1440 × 810 原图

| 场景 | 修前 | 修后 | 放大 |
|---|---|---|---|
| 角色页单选与小卡 | [修前](hydrogen/before-character.png) | [修后](hydrogen/after-character.png) | [最近邻](hydrogen/compare-character.png) |
| 四人房睁眼 | [修前](hydrogen/before-room.png) | [修后](hydrogen/after-room.png) | [最近邻](hydrogen/compare-room.png) |
| 四人房眨眼 | [修前](hydrogen/before-room-motion.png) | [修后](hydrogen/after-room-motion.png) | [最近邻](hydrogen/compare-room-motion.png) |
| 大厅 | [修前](hydrogen/before-valley.png) | [修后](hydrogen/after-valley.png) | — |
| 大厅闭眼 | [修前](hydrogen/before-valley-motion.png) | [修后](hydrogen/after-valley-motion.png) | — |
| 奔跑 | [修前](hydrogen/before-run.png) | [修后](hydrogen/after-run.png) | — |
| 持枪 | [修前](hydrogen/before-armed.png) | [修后](hydrogen/after-armed.png) | [最近邻](hydrogen/compare-armed.png) |
| 满席与抽屉 | [修前](hydrogen/before-drawer.png) | [修后](hydrogen/after-drawer.png) | — |
| 守卫预览 | [修前](hydrogen/before-zone.png) | [修后](hydrogen/after-zone.png) | [最近邻](hydrogen/compare-zone.png) |

## 回归

- [右向](hydrogen/right.png) 与 [左向](hydrogen/left.png) 每行依次为待机、走、跑、起步和停止。按 40 × 40 格的三倍渲染逐帧翻转比对，27 对像素完全相同。测试逐像素核对可见掩码及原始轮廓，未移除原有不透明像素。
- [同一动画实例的动作切换](hydrogen/switch.png) 从睁眼、闭眼、睁眼进入起步、行走、跑动、停止及待机。自上而下为舞台、朝右空手、朝左空手、朝右持枪、朝左持枪。两行持枪用卡宾枪实际握点和待机姿态绘制。检查中未见胸前透景或重复手臂。[局内实图](hydrogen/report-3.png) 使用单机河谷三名 Hydrogen 守卫，含受击和持枪。未遍历全部武器，也未另开联机对局。
- 隔离私有桌面运行 review23，设置 LANTERN_HYDROGEN=1 可复现专项取景。移除此变量后重跑正式 60 图。替换角色、奔跑、持枪卡片和四人、眨眼、满席两个尺寸共 12 张。四人房其余角色、角色页其他卡片均未变，其他静态页无变化。沿用选点及实战模拟原图，重跑时仅随机点位或小地图等动态区域有差异。两份正式清单由 scripts/verify_v23_images.py --write 更新后无参数复验，专项原图单独列在 [像素比对与哈希](logs/hydrogen-images.txt)。
- [检查与定向测试](logs/hydrogen.txt) 包含客户端、服务端及 review 检查，5 项测试通过。采用本地隔离路径和静音回退，未运行竞技 Bot 或替身。
