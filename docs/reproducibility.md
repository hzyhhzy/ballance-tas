# 在固定接触顺序下复现原版回放

本分支从 [bzy-nya/ballance-tas 的 25384f9](https://github.com/bzy-nya/ballance-tas/tree/25384f93de3c2b680fa62d6397e30717149b8acf) 演进而来。无窗口 `Rules` 模拟的对照环境为 **官方 BML+ 0.3.14、x86 Player 0.3.9 和 [TASSupport](https://github.com/hzyhhzy/BallanceMods/tree/codex/tas-stable-playback/TASSupport)**。游戏端只需一个插件。请勿叠加接触排序、换向补丁或另一个 TAS 插件。模拟器在 13 关都按相同规则处理接触。旧录像若录制于其他接触顺序，可能在两端同帧掉球。

## 回放配置

| 环境变量 | 默认值 | 说明 |
|---|---|---|
| `BALLANCE_BML_VERSION` | `0.3.14` | 可选 `0.3.4`。版本控制对象注册顺序、游戏回调和计时口径 |
| `BALLANCE_RELEASE_HELD_FORCES` | 新版 Rules 为 `1`，旧版为 `0` | 对应 TASSupport 的 ResetPlayerForces，移除球体时清理仍按住的施力引用 |
| `BALLANCE_LOSSLESS_TURN` | `0` | 与插件的 LosslessTurns264 一起设为 `1`，用于按该规则制作的 264 Hz 转向输入 |

新建回放时读取设置。可用 `bootstrap_headless_loaded_with_fixes` 显式传入版本和 `ReplayFixes`，在同一进程并存多个配置。快照记录这些选项，恢复时会拒绝不兼容的配置。切换版本或选项后请重放输入并重建快照。

旧版 SR 每帧用单精度累加，新版使用双精度累加，公共接口均返回单精度。0.3.14 在冲线后读取的即时 HS 接口可能为零。请用结算前的能量、生命与关卡奖励计算最终成绩。计时表读数和扣能量由不同逻辑处理。

开启 TAS 后，配套 TASSupport 默认启用 `Replay.Enabled`、`StableContacts`、`ResetPlayerForces` 和 `GuardPrecision`。接触排序匹配模拟器，精度保护作用于游戏线程。Rust 的 `x87-native` 是模拟计算选项，独立于游戏端的精度保护。插件默认开启 `Misc.PlayThroughSettlement`，冲线后继续按录像时钟运行至结算。升级保留已有配置中显式设为 0 的选项。

物理修复涉及碰撞候选的入队与处理顺序、连续碰撞检测、接触与休眠状态、浮点中间结果。关卡逻辑修复涉及过盘前后的分数球、结算、计时和相机更新。升级后请从原始输入重新生成搜索快照。

静态网格上，若球的最近点从顶点转向棱的预测时间距本次查询起点不足 1 微秒，原游戏会根据间隙和速度延后重新检测。模拟器默认应用这条规则。HS13 的一份 264 Hz 木球输入曾在零基第 51,764 帧出现速度差，提前 58 帧冲线。修复后第 53,524 帧冲线，59,599 帧可比记录与实机一致。单元测试 `immediate_vertex_crossing_delays_the_edge_solver_until_the_native_queue_key` 同时校验原版的切换和碰撞时间。

本次还复核了 103 组已采集的原版记录，共 2,833,073 帧。主测试包含 13 关的 70 份输入，其他组包括换向、绘制和文件格式变体。另用省略修复项的配置重跑了 6 份输入，包括 HS01 4742 和两份 HS13 整关录像。所有比较均以可读取的字段和帧为限。

例如，HS13 的一个木槽用例在第 41,279 帧附近有多个网格同时达到重检条件。原版一次最多处理 102 项，顺序会影响哪些网格延后。旧版提前 8 帧把一对三角面加入候选，最近点落在顶点上。原版稍后检测时最近点已经落在棱上。到第 42,610 帧才出现第一处速度差。v38 保留网格遍历顺序和同值时的历史回调次序，复现了原版第 45,606 帧的掉球。

## 在 Windows x64 上构建

使用 MSVC 工具链，在仓库根目录运行。下列选项与验证构建一致。Python 工具使用 Python 3.11 以上版本和 `psutil`。

```powershell
$env:CARGO_PROFILE_FAST_OPT_LEVEL = '2'
$env:CARGO_PROFILE_FAST_CODEGEN_UNITS = '8'
$env:RUSTFLAGS = '-Clink-arg=/cgthreads:1'
$env:RAYON_NUM_THREADS = '1'
cargo build --locked -j 1 --profile fast --features x87-native,physics-trace -p ballance-search --bin hs13_trace --bin search_replay --bin branch_probe --bin snapshot_trace --bin score_trace --bin wide
cargo test --locked -j 1 --profile fast --features x87-native,physics-trace -p ballance-tas --test replay_settings --test native_checkpoint
```

## 只运行模拟器

把示例文件名换成自己的 TAS。导出器使用 `Rules`、`LegacyHeldOnly` 和 `PlayMinionMode::Original`。帧号从 0 开始。尽管名称中有 13，`hs13_trace` 的最后一个参数可以指定第 1 到第 13 关，前一个参数为最大帧数。

```powershell
.\target\fast\hs13_trace.exe .\run.tas .\rust.csv 100000 13
python tools/repro/settle.py run.tas --level 13 --recorded-only
```

`settle.py` 在 `OnPreEndLevel` 读取含关卡奖励的分数。省略 `--recorded-only` 时，若已进终点但结算未完成，脚本会在临时副本后追加空输入，核对原有帧并分开报告结果。

## 与原版 Player 对照

官方 BML+ 0.3.14 下使用上面链接的 TASSupport。开启 `Enable`、`LegacyMode`、`PlayThroughSettlement`，保留默认的 Replay 配置。若录像在冲线后、结算前结束，插件会延用最后一个有效帧长并补空输入。单插件运行时可直接在日志中查看结算读数。

需要逐帧对照时，再添加输出对应 CSV 格式的 TrajectoryLogger。以下命令只读取已录制的游戏轨迹。Rust 导入器使用每帧 8 字节的旧格式。参数依次为输入文件、轨迹、要比较的帧数、关卡及实机 SkipRenderUntil。比较到输入末尾或指定帧数，以先到者为准。如需覆盖录像结束后的结算，请给模拟器的输入副本补齐同样的空帧。

```powershell
$env:BALLANCE_BML_VERSION = '0.3.14'
.\target\fast\wide.exe .\run.tas .\native.csv 12358 13 999999
```

请检查输出的 `ok`、`start`、`last`、`absent` 和各字段的首差。主球物理化前的空记录和原游戏没有提供的非有限数值不做数值比较。场景位置、线速度、角速度、主球与镜头矩阵、能量、命、计时和事件都使用各自的有效帧范围。

## 0.3.14 的验证范围

实机使用 [TASSupport 18a4c55](https://github.com/hzyhhzy/BallanceMods/tree/18a4c55e5fa0469898a7f87f3335efdfb9b2fe5b/TASSupport)。主测试覆盖 13 关的 70 份不同输入，共记录 2,144,205 帧，其中 1,959,936 帧有可比的 SR 读数。逐帧核对的可比字段一致，41 份输入到达结算，覆盖全部 13 关。样本也包括未完成的片段和会掉球的旧路线。

第 7 关有一个变球中解除暂停、随后掉球再重生的样本。游戏端在移除旧球时清理施力引用并解除残留的碰撞音效监听器。此前的两批测试中，带记录器时 3/20 次、仅装回放插件时 1/26 次异常退出。修复后按相同条件重测，46 次均正常结束。模拟器不播放音效，物理侧只需对应处理施力引用。

HS13 的一段 24,136 帧输入另作换向测试。264 Hz 无损转向开启时，一次转向、三次转向和固定视角的主球轨迹与计时一致。关闭选项后，转向输入与固定视角从零基第 6,568 帧起出现位置差别。

以上结果限于所测样本和设置。确定性排序可能改变历史录像的结局。新路线请保留同版本实机回放。

## 旧版 v38 的环境检查

以下 Python 启动器及环境哈希只适用于原来的 0.3.4 组合。需要复核旧档案时先设置 `$env:BALLANCE_BML_VERSION = '0.3.4'`，并使用相应版本的回放工具。

实机验证需要自行准备游戏、模组和能导出相同 CSV 格式的记录器。参考环境为 BMLPlus 0.3.4、TASSupport 0.3.0、BallanceContactStabilizer 1.0.0 和 TrajectoryLogger 0.1.8-hs01.1。关闭 PhysicsDeterminizer 和额外界面，启用回放并设置 `AutoLoadTAS Trial`、`ExitOnFinish 1`。文件哈希见 [environment.json](../tools/repro/environment.json)。

```powershell
python tools/repro/check_environment.py --source .\local\game --logger .\local\TrajectoryLogger.bmodp
python tools/repro/native_check.py run.tas runs/check01 --level 13 --source .\local\game --logger .\local\TrajectoryLogger.bmodp --matrices --clocks
python tools/repro/compare_trace.py runs/check01/native.csv runs/check01/rust.csv
```

指定尚不存在的输出目录。`native_check.py` 在临时副本中回放，检查日志中的 `stable CK object IDs`，并将对照结果写入 `result.json`。默认跳过绘制，传入 `--render-from 0` 可从头绘制。退出码 0 表示可比范围相符，1 表示差异或执行失败，2 表示录像覆盖不完整或参数有误。请同时查看最后的共同帧、未配对行及结局。

已有本地 v38 验证档案时，可用 `retest.py --manifest <validation.json> --workspace <档案根目录>` 重跑所选输入。`rebuild.py --release <补丁包目录> <上游仓库> <新目录>` 用于从原补丁包独立重建。直接编译此 fork 无需补丁包。各工具的 `--assets` 指向包含 `assets/` 的目录。

## v38 的历史验证范围

v38 发布时的 497 项本地对照覆盖 13 关、483 个不同输入摘要，全部在所比字段和帧范围内相符。483 项重跑后与之前经实机核验的轨迹文件逐字节一致，另外 14 项对照了新的实机记录。比较包含位置、速度、角速度、能量、命数及事件，在可读单精度范围内不加容差，正负零等价。HS13 的 8597 分样本在第 49,780 帧进入终点，第 55,303 帧完成结算。

样本含片段、掉球和同一路线的变体，第 9 关仍缺少通关输入的终点验证。统计不代表任意新路线、硬件或绘制效果都已验证。提交成绩前建议在相同配置的原版 Player 中完整复播。
