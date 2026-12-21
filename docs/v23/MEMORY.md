# v23 客户端内存与截图复核

基于二轮 6ca65ed31b118c91f54175a378f6e2a41e011f63。仅调整客户端文字缓存、采样与验收记录。房间协议、配置、静音回退、音频素材和独服模拟均保持原样。原报告中的独服满载与玩法回归沿用二轮记录。

## 结论与对照

二轮有真实的渲染内存回归。修复后连续切页在预热后稳定。没有把无输出设备当作唯一原因，也没有关闭声音处理、缩小截图或删减场景。表内均为 Windows x64 release 子进程峰值，单位为字节。峰值工作集与提交量可以发生在不同时间。

| 流程 | 二轮工作集 | 修复后工作集 | 修复后提交量 |
|---|---:|---:|---:|
| [review23 连续导出 60 张](logs/mem-final-img.txt) | 1,685,725,184 | 559,230,976 | 490,905,600 |
| [solo_menu 含双人回环房间](logs/mem-room.txt) | 2,275,573,760 | 470,863,872 | 371,888,128 |
| [待机和 30 轮切页](logs/mem-long.txt) | 未测 | 453,304,320 | 355,123,200 |

- [原二轮程序重跑](logs/mem-before.txt) 在未附加房间、尚未加载 GameAudio 的情况下，菜单返回后跨页，1.25 秒为 579,649,536 B，2.27 秒为 1,413,898,240 B。此段复用同一个 1440 × 810 目标，未导出 PNG。随后布防阶段基本持平。[二轮截图程序重跑](logs/mem-before-img.txt) 峰值为 1,349,922,816 B。两者峰值随运行变化。脚本只读取子进程，未把 Python、编译器或独服计入。
- 只移除新标签触发的 flush、保留淘汰前 flush 的诊断版本仍有 [1,676,935,168 B](logs/mem-noflush.txt) 和 [1,368,076,288 B](logs/mem-noflush-img.txt) 峰值。二轮每个字形页重新解析整份约 10 MB 字体，且框架在新增字形后需要上传整页，图集扩容还会重排。没有按分配器或显卡驱动拆分这几项开销。改为一份 fontdue 字体，保留原光栅高度、对齐与字距，单字局部上传，固定 1024 × 1024 RGBA 页最多三张，页本体共 12 MiB 上限。淘汰前提交已有绘制，删除旧映射。[同样不进房的点击对照](logs/mem-atlas.txt) 降到 420,151,296 B，[截图对照](logs/mem-atlas-img.txt) 为 559,312,896 B。
- 静音混音线程每轮重用同一块缓冲，消费队列并移除播完的声音。完整音频加载和实际播放请求均保留在待机测试中，播放音量为零。没有对队列长度单独插桩。无设备回退日志见 [audio](logs/audio.txt)，无 panic。回环房间 4QCM 的建房、切图、加入、CRC A6D12975、准备切换、离房见 [clicks](logs/clicks.txt)。
- [额外字形轮换](logs/mem-evict.txt) 在导图后继续绘制 4,096 个不同汉字，跨过三页容量，重画相同中英混合标签，前后全帧最大单通道差为 0，峰值工作集 564,273,152 B。

## 归一流程与趋势

私有桌面、低于普通优先级。约每 200 ms 调用 GetProcessMemoryInfo，当前值取 WorkingSetSize 和 PagefileUsage，峰值取 PeakWorkingSetSize 和 PeakPagefileUsage。提交量不是实际换出量。采样行的最后一列记最近生成的阶段标记。表内为该阶段首末采样，十进制 MB。

| 阶段 | 时间范围（秒） | 工作集 | 提交量 |
|---|---|---|---|
| 首次大厅 500 帧 | 1.63–17.33 | 443.60 → 425.79 | 345.92 → 328.04 |
| 第 1–10 轮 | 17.53–22.02 | 432.63 → 449.56 | 334.87 → 351.54 |
| 第 11–20 轮 | 22.22–26.91 | 449.56 → 449.56 | 351.54 → 351.54 |
| 第 21–30 轮 | 27.11–32.14 | 449.56 → 449.28 | 351.54 → 351.25 |
| 返回大厅 500 帧 | 32.34–47.66 | 449.54 → 449.15 | 351.51 → 351.12 |

同一个进程反复走游戏的动态背景、人物、菜单、离线商店和命中处理，每轮 7 次顶栏操作、6 次 Esc 和 1 次角色返回，共 [420 次逐步断言](logs/mem-navigation.txt)。每步向实际混音队列送一条零增益短音。进程约 49 秒，覆盖预热和重复操作，未覆盖数小时运行、实体扬声器或 GPU 驻留测量。使用 review 入口隔离线上检查，没有启动会自动联网的完整客户端入口。

## 复现与图包

在隔离的 APPDATA、LOCALAPPDATA、TEMP、TMP 下按 [构建日志](logs/build.txt) 编译。双端检查及 release 构建零警告，[11 项定向测试](logs/mem-tests.txt) 通过。以下命令从仓库根目录执行，预先创建全新输出目录。trend 仅操作自己的子进程，最终脚本在采样提交量超过 1 GiB 或运行超过 180 秒时停止，初次诊断使用 2,400 MiB 阈值。这是轮询保护，独服的 Windows Job 限制另见主报告。

```powershell
python scripts/measure_valley.py trend target/release/examples/review23.exe target/images-new
$env:LANTERN_REVIEW_TREND='1'
python scripts/measure_valley.py trend target/release/examples/solo_menu.exe target/trend-new
Remove-Item Env:LANTERN_REVIEW_TREND
$env:LANTERN_REVIEW_GLYPHS='1'
python scripts/measure_valley.py trend target/release/examples/review23.exe target/evict-new
Remove-Item Env:LANTERN_REVIEW_GLYPHS
python scripts/verify_v23_images.py
```

附加双人测试时按主报告启动本机回环独服，为 solo_menu 设 LANTERN_REVIEW_PORT，关闭趋势选项。核验脚本使用 Pillow，默认只读。换图后加 --write 从同一次读取更新两份清单，再无参数校验。解压证据包后可对内附脚本传 --root 和解压目录。

二轮中文截图仍可用于讲解功能和布局。正式验收以此次重新导出的 60 张和新校验值为准。两次修复后的导出有 52 张字节相同，选点、报点、治疗及投掷的两档画面有模拟差异。与二轮相比，文字纹理采样也有细小差异，不能混用旧哈希。[逐图像素对照](logs/memory-pixels.csv) 和 [截图目录](SCREENSHOTS.md) 可查。已复看两档画面，未发现字形黑块复发。
