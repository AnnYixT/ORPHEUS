# ORPHEUS · `memcpy-fixes` & `ZXYM12.11` 全价值数据驱动移植总计划

> **总目标**：将 PR `#225` 合入 PR `#222`，吸收 `memcpy-fixes@8a418ea4` 的全部 253 项契约与 `ZXYM12.11`（Build 419）积累的全部客户端协议、渲染、32 英雄与 28 张普通地图实机发现，**全部改造成 100% 由 `104319` CASC（`.003` / `.01B` / `.00C` / `.0C5` / 地图块）数据驱动的通用 Rust ECS + StateScript 引擎能力**，零硬编码、零英雄旁路，最终完成原版 `1.74.0.0.104319` 客户端验收并合入 `rust`。

---

## 一、 基线盘点与零硬编码铁律

### 1. 当前基线
| 分支 / 来源 | Commit / Build | 状态与定位 |
| --- | --- | --- |
| `origin/rust` | `71adc78d` | 主开发分支（已开启分支保护，需 7/7 GitHub Actions 全绿） |
| **统一主线 PR `#226` (`feat/memcpy-unified`)** | `0eba6e41` + `2d2b2b57` | **Draft / 活跃主线**；已合入 `#222` + `#225` + 阶段 0/1/2 + `Aetheria-ona/integration/memcpy-104319`，全量 14 项门禁与 7/7 CI 绿 |
| PR `#222` (`feat/memcpy-stage1`) | `6abf110a` | **Closed (superseded by #226)**；全部 90 commits 与作者历史已完整保留在 `#226` |
| PR `#225` (`feat/venom-mine-ecs-presentation`) | `f1c3c24c` | **Closed (superseded by #226)**；全部 commit 与作者历史已通过 `cd44b712` 合入 `#226` |
| `Aetheria-ona/ORPHEUS` (`integration/memcpy-104319`) | `2d2b2b57` | **已合入 `#226`**；完整带入 104319 四模式（攻防/推车/混合/控制）、运载车、出生室/路径门、破坏物、血包、刚体与季节预设（300+ 文件，`+57k` 行，全量行为契约） |
| `origin/memcpy-fixes` | `8a418ea4` | 源分支；剩余 **13 项活跃代码缺口（honest gaps）** + **59 项英雄/投射物草案（donor-aspirational）** |
| 参考资料 `ZXYM12.11.rar` | Build 419 (`2026-12-11`) | Python 版 `ow174` 实机核对参考库（668 模块 / 211 份核对文档），仅作为 `104319` Wire 协议与客户端渲染字典使用 |

### 2. 零硬编码铁律（将 Python 经验转化为通用 Rust 引擎机制）
`ZXYM12.11`（Python）为了快速验证写了大量英雄专属文件和魔数；在 ORPHEUS Rust 仓中，**只提取它的“原版 `1.74` 客户端协议真相”，绝不照搬它的硬编码结构**。每一条实机经验都必须按以下映射做通用化落地：

| Python 版发现的实机真相 | Python 硬编码做法（严禁照抄） | ORPHEUS Rust 零硬编码实现方式 |
| --- | --- | --- |
| 某些实体 `OP_CREATE` 必须带 `WITH_MOVEMENT`（冰墙/炮台/岩浆池），某些带了模型会消失（艾什雷管） | 按实体 GUID `if def in (0x2903, 0x2658, 0x0932)` 特判 | `orpheus-assets` 导出每个 `.003` 的组件标志（是否含 `STU_50BA775C` / `STUCharacterMoverComponent`），`sim` 自动决定是否发 `WITH_MOVEMENT` 并锚定 `frame_back = current_tick` |
| 含碰撞体部署物设 `parent=body` 会 62.5 Hz 抽风（小美冰箱） | 在 `mei_ice_block.py` 特判 `parent=None` | 根据 `.003` 是否含 `STUContactSetComponent` + `STUPetComponent` 自动禁止挂父骨骼，统一走世界坐标 + 组件 `72`（`pet_owner`） |
| 实体缩放、重力、弹跳弹性、引信时长（`0.42x`、`1.75`、`0.5`、`0.7s`） | 写常量在英雄 `.py` 文件里 | 全部由 `orpheus-assets` 从 `.003` 实体组件与 `.01B` `STUConfigVar` 提取并喂入通用物理/投射物系统 |
| 护盾血条、哨戒炮展开、传送门漩涡、轮胎血条与镜头高度（`var 38`/`639`/`699`/`1732`/`1737`、`st=4/12/26`） | 在每个英雄 `.py` 手工塞变量号和状态号 | 补齐 `orpheus-statescript` 缺失的原版 STU 节点（`STUStatescriptStateChaseVar`、跨实体 `EntityVar` 读写、相机节点 `m_F4669F53` / `m_1A76C130` 碰撞抬升字段、组件 `44`/`72` 同步），让原版 `.01B` 图自己算出来 |
| 28 张图的 78 出生室、910 门/光墙、40 占领区与攻守中文提示 | 离线手写表与模式特判 | 全部由 `orpheus-assets` 从 28 张地图的 CASC 实体放置与 `.0C5`/`.01B` 模式图统一导出，由通用模式状态机消费 |

**强约束**：全程守住 14 项 [code_quality_gates.rs](../rust/tests/code_quality_gates.rs)（单文件 `< 1,500` 行、生产零 `.unwrap()`、零非 Rust 脚本、零英雄 GUID / 静态技能表 / 十进制图号硬编码、`#![forbid(unsafe_code)]` 仅限 `launcher`/`relay`），以及唯一 `bevy_ecs::World`（`RoomScriptWorld`）单一宿主原则。

---

## 二、 7 阶段实施路线图

### 阶段 0：工程底座、中继与调试闭环加固（✅ 已完成 · `c998cb2c`）
先把中继、定时精度与日志闭环修稳，确保后续所有实机测试可复现、可留档：
1. **修复纯 Rust 中继原生 Windows Hook 失败**：在 [gallery_patch.rs](../rust/crates/relay/src/gallery_patch.rs) 放开 `PAGE_EXECUTE_WRITECOPY` 回退的 `ops.is_wine()` 限制（已核实 [win_relay.rs](../rust/crates/relay/src/win_relay.rs) `tv_usec` 已是 `0`，不存在 Python 版 Build 416 的 30ms `select()` 31 FPS 阻塞），解决原生 Windows 下 `stage=preview constructor exchange error=87`。
2. **Windows 62.5 Hz 高精度定时器**：借鉴 `ZXYM12.11` Build 416，在 Windows 服务端启动入口（系统边界层，不破坏 `sim` 的 `#![forbid(unsafe_code)]`）加入 1ms 定时器粒度 RAII 保护（`timeBeginPeriod(1)` / `timeEndPeriod(1)`），消除默认 15.6ms 时钟粒度造成的跳帧抖动。
3. **服务端日志自动落盘 + 清理警告**：为 `orpheus.exe` 增加同时落盘到 `orpheus_server.log` 的日志输出（关窗口不丢报错）；清理 `rust/src/server/router.rs` 的 8 个 `dead_code` 警告。

---

### 阶段 1：将 PR `#225` 干净合并进 PR `#222`（`6abf110a`），统一集成基线（✅ 已完成 · `cd44b712`）
从 `origin/pr/222`（`6abf110a`）切出统一维护分支，合入 `origin/pr/225`（`f1c3c24c`），一次性解清 26 个重叠文件中的 **4 处核心语义冲突**：

| 冲突模块 | 涉及文件 | 统一合并策略 |
| --- | --- | --- |
| **1. 部署物与诡雷表现** | `deployables/{mod,spawning}.rs`、`impact_mine.rs`、`mine_room.rs` | 保留 `#225` 的一次性表现快照与启动消息机制，统一挂到 `#222` 的 `owner_wire` 与 `deployables` 生命周期 |
| **2. 观察者重投影与投射物递送** | `game_replication/delivery/{mod,input_and_weapons,presentation}.rs`、`script_snapshot_wire.rs` | 保留 `#225`“本地投射物表现不等旧躯体快照”与“诡雷 ACK 变更重投影”逻辑，与 `#222` 的 `scripted_projectiles` / `remote_control` 合并 |
| **3. 统一三元归属路由** | `script_requests/{mod,apply}.rs`、`room_script_world/{mod,native_and_vars,voice_and_messages}.rs`、`script_player/lifecycle.rs` | 统一区分 `creator`（创建者）、`component-72`（原版 `pet_owner`）与 `possession`（当前控制权），消灭并存旁路 |
| **4. StateScript 表达式查询** | `statescript/src/script_expr/evaluator/config_vars.rs`、`world.rs` | 合入 `#225` 的英雄/实体定义只读查询并与 `#222` 已有分支去重 |

- **阶段 1 验收**：`#225` 的 `mine_presentation` / `actor_rekey` + `#222` 全部 1,150+ 单测 + 14 项 `code_quality_gates` 全绿。

---

### 阶段 2：先收割 `ZXYM12.11` 的 5 大通用客户端协议机制（✅ 已完成 · `0eba6e41`）
把 Python 分支实机踩出来的通用底层协议规律，一次性做成 `orpheus-assets` / `orpheus-statescript` / `orpheus-sim` 的通用基础设施，**零英雄特判**：

1. **CASC 组件驱动的 `OP_CREATE` 运动与挂载策略**（源自 Build 411/412/418/419）
   - `orpheus-assets` 自动导出每个 `.003` 的组件位图（`STU_50BA775C`、`STUCharacterMoverComponent`、`STUContactSetComponent`、`STUPetComponent`）。
   - 携带运动组件的实体自动下发 `WITH_MOVEMENT` 且 `frame_back = current_tick`（消除原点渲染与 `0xFFFFFFFE` 阻塞）；无运动组件的实体禁止误加 `WITH_MOVEMENT`（防止落地模型消失）。
   - 携带 `STUContactSetComponent` 的部署物强制世界坐标 + 组件 `72` 归属（彻底根除父子碰撞排斥 62.5 Hz 抽风）。
2. **新实体首帧 `action_sequence` 防吞动作机制**（源自 Build 418）
   - 修正实体创建首帧回放时把 `action_sequence` 误写入 `stream.full()` 基准的问题，避免新实体随后触发的爆炸、火球、冲击波动作被过滤吞掉。
3. **通用组件 `44`（控制权交接）+ 组件 `72`（原版归属）+ 相机防穿模字段**（源自 Build 408/412/418/419）
   - 在 `orpheus-statescript` 相机状态节点完整解析 `m_F4669F53`（地面碰撞抬升）与 `m_1A76C130`（垂直净空）；按原版图的控制状态生命周期自动切换组件 `44` 与组件 `72`，并在归还控制权时下发平滑校正窗口。
4. **通用换英雄/离场部署物回收 + 预测主弹体回绑**（源自 Build 408/411）
   - 角色换英雄或离场时，按 ECS `creator` 关系自动销毁/回收名下全部活跃部署物；射手侧面向本人的附着/侦察效果优先回绑已确认预测主弹体 ID，修复穿墙轮廓丢失。
5. **通用滞空冲量补步落地 + 发送队列防拥塞保本机位姿**（源自 Build 396/412）
   - 服务端偶发跨帧抖动时对滞空受击 NPC/角色补步推进 `mover.step()` 直至平稳落地（根治击飞永久悬空）；单帧同步队列紧张时优先保证本机移动位姿，消除布雷/多实体刷新时的手感卡顿。

---

### 阶段 3：击穿 PR `#222` 当前已暴露的 5 个实机硬伤
在阶段 2 通用底座之上，集中修通 [STATE.md](STATE.md) 里挂着的 5 项实机问题：
1. **莱因哈特护盾（屏障）客户端可见性与弧形血条**：校验屏障实体的组件 `72`、`OP_CREATE` 运动/挂载字段与原版图同步变量流出，实机确认客户端渲染盾面、血条随受损变化、敌方弹道被挡且友方穿透。
2. **莱因哈特冲锋（Charge）钉墙伤害 & 撞后解锁技能**：沿着 `charge.rs` 与 `reinhardt_recovery.rs` 修通撞人夹带、撞墙伤害判定与能力结束态释放。
3. **烈焰打击外观/轨迹修正 & 裂地猛击冲击波/倒地动画**：打通投射物原生运动状态编码与地面波浪/目标倒地动画状态同步。
4. **狂鼠轮胎（RIP-Tire）完整实机闭环**：前摇保持组件 `44` 在本体 → 激活移交轮胎并做地面高度防钻地 → 真实 CASC 重力与净空驾驶镜头 → 10 秒倒计时/血量 HUD → 原版引爆 VM 语义 + 击杀播报 + 归还本体平滑校正。
5. **巴蒂斯特增幅矩阵 + 黑百合剧毒诡雷联合实机验收**：确认矩阵伤害与治疗双增幅（含双客户端联机视角）、诡雷待机动画、技能图标指示箭头与毒伤回收全部正常。

---

### 阶段 4：清零 `memcpy-fixes@8a418ea4` 剩余全部 13 项 `honest gaps`
逐组对照 `origin/memcpy-fixes` 移植至新多 crate 架构并补齐回归测试：
- **4A · 实体同步与投射物（6 项）**
  1. `animation elapsed-time layout`（动画已播时长布局编码）
  2. `projectile native motion state`（投射物原生运动状态同步）
  3. `projectile owner existence`（投射物归属实体存在性校验）
  4. `shot-owner presentation capture`（射击归属表现捕获）
  5. `native owner marker inputs`（原生归属标记输入同步）
  6. `room script actor publication`（房间脚本角色发布）
- **4B · 空间与放置判定（3 项）**
  7. `capsule placement validity`（胶囊体放置合法性检查）
  8. `deployable sight origin`（部署物视线/炮口起点计算）
  9. `relative model-frame volume`（相对模型局部坐标系体积）
- **4C · 战斗事件与击杀播报（2 项）**
  10. `confirmed-elimination gameplay listeners`（确认击杀后的 StateScript 监听分发）
  11. `kill-feed admission`（击杀播报准入与延迟就绪队列，结合 Build 399 等待玩家界面就绪）
- **4D · 机器人与大厅（2 项）**
  12. `stock bot timed motion`（靶场机器人定时运动）
  13. `lobby ambient chat`（大厅环境聊天）

---

### 阶段 5：榨干 `memcpy-fixes` 剩余 59 项 + `ZXYM12.11` 32 英雄实机细节（按通用机制分 4 批收口）
不按英雄写特判，而是**按底层缺失的 StateScript 节点与通用物理机制补齐**，再用对应英雄组的行为契约与 `1.74` 实机验收（全面解除 `#[ignore]`）：

- **5A · 屏障 / 矩阵 / 机甲与生命池机制**
  - 通用持盾/放置屏障碰撞网格（由 `orpheus-assets` 从 CASC `.00C` 派生）与能量/护盾回复；通用伤害吸收矩阵拦截；通用变身/乘员脱离（`possession` + 组件 `72` 归属消除己方红 `!` 警报）；通用临时护甲/大招额外生命池与血条上限同步。
  - *验收英雄*：莱因哈特、布里吉塔、奥丽莎、西格玛（盾 + 引力乱流飞行）、温斯顿（罩子 + 暴怒 1000 血）、查莉娅（双盾边框与能量成长）、D.Va（矩阵、自毁机甲、弹射/召唤）。
- **5B · 弹跳 / 引信 / 燃烧 / 延迟补偿投射物机制**
  - 通用 CASC 驱动的投射物多次弹跳（弹性/摩擦/触地引信）、空中可射击投射物安全延迟补偿胶囊（限制回溯并以当前弹体为爆心防炸脸）、持续灼烧区域与附着型移动声呐/粘附炸弹、通用径向击退与自伤倍率。
  - *验收英雄*：狂鼠（榴弹弹跳爆炸 + 捕兽夹斜坡贴地）、艾什（雷管 + 鲍勃开火）、猎空（脉冲炸弹粘附与范围罩）、半藏（侦察箭穿墙轮廓与附着跟随 + 双龙）、法老之鹰、士兵：76。
- **5C · 贴墙/多端联动部署物与形态输入锁机制**
  - 补齐 `STUStatescriptStateChaseVar` 展开动画与跨实体 `EntityVar` 双向同步（解决哨戒炮模型展开、传送面板双端漩涡激活）；补齐放置确认瞬间锁定瞄准朝向（解决甩枪歪冰墙）；补齐接地锁位刹停；补齐炮台挂点炮口发射与三项移动输入限制读取（解决堡垒架枪漂移、铁拳升空接 `E` 屏蔽窗口严格跟随能力状态节点）。
  - *验收英雄*：秩序之光、托比昂（炮台 + 熔火核心岩浆 + 热力过载）、小美（冰墙 + 冰箱）、破坏球（地雷禁区法线贴地 + 感应护盾）、末日铁拳（上勾接 `E` + 毁天灭地保底落点）、堡垒。
- **5D · 治疗 / 复活 / 复制 / 减益与全英雄音效反馈机制**
  - 通用敌伤友奶投射物/射线、延迟落地释放与衰减护盾、离视野超时脱落附着光环、实体复制替换、通用确认伤害/爆头原版射手音效与受击死亡语音。
  - *验收英雄*：安娜、卢西奥、禅雅塔、天使、莫伊拉、黑影、回声。

---

### 阶段 6：地图规则、原生 HUD 与靶场收口（核心底座已随 `integration/memcpy-104319` 合入）
> **已随 `Aetheria-ona:integration/memcpy-104319` (`2d2b2b57`) 合入的核心底座**：
> - 攻防 / 推车 / 混合 / 控制四模式的原版 `.01B` 状态机与 HUD 栈、加时精确引信与重夺保加时、五回合/子图轮换与慢动作、开局/检查点/终局播音员与音乐；
> - 运载车激活订阅、推车速度/自动行进/防方等待回退/路点停留/车旁持续治疗/解锁与结算动画/斜坡车顶骑行；
> - 出生室回血与换英雄资格、首轮集结门复位、混合图限行标识、路径门原版位姿与碰撞、两队动态复活点候选；
> - 地图破坏物与断裂掩码同步、静止载具与移动物件碰撞、普通地图与靶场原版血包脚本、脚本化刚体球实体、地图放置语音、行动档案与怪鼠复仇季节自定义预设。

本阶段缩减为**实机验收与剩余差集收口**（零硬编码）：
1. **28 张普通地图出生室、门禁与占领区全量实机核验**（源自 Build 397/400）
   - 对照已合入的原版模式/门禁/占领区实现，核验全部 28 张普通地图（78 出生室阶段、910 处门/光墙、40 处占领区）在准备期锁门、开局同步撤光墙、敌方出生室拒入与检查点切换下的实机一致性，补齐缺失地图放置覆盖。
2. **原生四模式本地化攻守提示与 TAB 战绩表复核**（源自 Build 396/399/400）
   - 复核简体中文客户端下攻守提示资源与全模式入场即启用的原生 TAB 战绩表（兼容真人与 BOT 席位、换英雄/复活保留按住与切换监听）。
3. **训练靶场剩余闭环打磨**（源自 Build 385/386/408）
   - 靶场脚本驱动的敌方英雄训练台（随图脚本自然生成/重生，零写死坐标）；
   - 靶场机器人受击头顶名称与红色分段血条（每攻击者独立计时刷新窗口）；
   - 训练场自动满大招逻辑：在所有大招持久实体/状态结束后延迟补满，且大招持续期间禁止提前充能。

---

### 阶段 7：全量门禁、纯 Rust 中继实机验收与正式合入 `rust`
1. **自动化全检（全部必须 0 警告 0 失败）**
   ```powershell
   cargo fmt --all -- --check
   cargo clippy --locked --workspace --all-targets -- -D warnings
   cargo test --locked --workspace
   cargo test --locked --test code_quality_gates
   ```
   以及带本地 `1.74` 客户端的资产推导回归：
   ```powershell
   cargo test -p orpheus-assets --test live_104319 -- --ignored
   ```
2. **真 `1.74` 客户端完整验收矩阵（纯 Rust `owwfd_relay.dll`）**
   - [ ] 训练靶场：黑百合诡雷、巴蒂斯特矩阵（伤 + 奶）、莱因哈特全套、狂鼠轮胎与榴弹、源氏反弹、艾什雷管与鲍勃、小美冰墙与冰箱、秩序之光炮台与传送门、半藏侦察箭与双龙、D.Va 自爆与矩阵、铁拳连招、靶场血条/音效/满大招。
   - [ ] 自定义房间（双客户端联机 + 四模式抽样图）：准备期门禁/光墙、开局放行、攻守中文提示、占点/推车进度、TAB 战绩表、晚进房（Late-Join）同步、击杀播报、换英雄清部署物。
   - [ ] 核查 `wfd.log` 全程 `err=0` 且无 `gallery` Hook 报错，`orpheus_server.log` 无 `InitFault` / `UnsupportedState`。
3. **发布收尾**
   - 更新 [STATE.md](STATE.md)（记录实机验收结果与 Commit SHA）与 [CHANGELOG.md](../CHANGELOG.md)。
   - 将主仓统一 Draft PR（`feat/memcpy-unified`）转为 Ready，等待 7/7 GitHub Actions 全绿后合入 `rust`（由 CI 自动发布新版 GitHub Release）；确认旧 PR `#222` 与 `#225` 均已关闭并注明由本统一 PR 接管合入、保留原作者完整提交记录。

---

## 三、 分支托管与 PR 推送节奏（方式 A · 主仓统一 Draft PR）

### 1. 分支与旧 PR 处置策略
- **统一开发分支**：在主仓库 `leafall903/ORPHEUS`（`origin`）上基于 `PR #222`（`6abf110a`）创建分支 `feat/memcpy-unified`，合入 `PR #225`（`f1c3c24c`），**完整保留原作者的全部历史 commit 与 Co-authored-by 归属**，不直接推送外部贡献者的 fork 分支（避免并发 push 冲突）。
- **Draft PR 与旧 PR 关闭时机**：完成**第 1 次推送（阶段 0 + 阶段 1 统一基线建立并跑通本地门禁）**后，在主仓开启 `feat/memcpy-unified -> rust` 的 **Draft PR**；随后评论致谢并关闭旧 PR `#222` 与 `#225`（明确指向新的统一 Draft PR 链接，确保外部协作者能无缝跟进）。

### 2. 6 个固定 CI 推送节点（每过一个里程碑立刻上云跑 7/7 CI）
不攒到最后一次性提交，每个里程碑本地跑通 `cargo fmt`、`cargo clippy`、`cargo test --locked` 与 14 项 `code_quality_gates` 后立刻 `git push origin feat/memcpy-unified`，用 GitHub Actions（Linux / Windows / MSRV 1.85）即时兜底：

| 推送节点 | 对应阶段 | 必须满足的本地门槛 | 推送后的动作 |
| --- | --- | --- | --- |
| **Push #1** ✅ | 阶段 0 + 阶段 1 | `#225` 合入 `#222` 无冲突、中继 `error=87` & `router.rs` 警告清零、14 项门禁 + 全单测绿 | 已在主仓开启 Draft PR `#226`，7/7 CI 绿后已评论并关闭 `#222` 与 `#225` |
| **Push #2** ✅ | 阶段 2 | 5 大通用协议机制（`STU_50BA775C`、`STUContactSetComponent`、`action_sequence`、组件 `44`/`72`、滞空补步）落地过测 | 已推送 `0eba6e41` 并验证 7/7 CI 绿 |
| **Push #2.5** ✅ | 合流 `integration/memcpy-104319` | 合入 `Aetheria-ona:integration/memcpy-104319`（`2d2b2b57`），解清冲突，14 项门禁 + 全量契约测试绿 | 推送并验证 7/7 CI 绿，同步更新阶段 6 范围 |
| **Push #3** | 阶段 3 | 莱因哈特护盾/冲锋/烈焰打击/大招、狂鼠轮胎、巴蒂矩阵与黑百合诡雷 5 项实机硬伤修通并完成真客户端复测 | 推送并更新 Draft PR 验收清单 |
| **Push #4** | 阶段 4 | `memcpy-fixes` 剩余 13 项 `honest gaps` 全部清零并补齐单测 | 推送并验证 7/7 CI 绿 |
| **Push #5（5A–5D）** | 阶段 5 | 按 `5A`（盾/矩阵/机甲）→ `5B`（弹跳/引信/燃烧）→ `5C`（部署物/形态锁）→ `5D`（治疗/复活/复制）每批收口一次 | **每完成一批推送一次**，保持小步可二分回退 |
| **Push #6（终版）** | 阶段 6 收口 + 阶段 7 | 28 图/中文提示/TAB/靶场差集收口，纯 Rust 中继全量实机验收打勾，`STATE.md` & `CHANGELOG.md` 就绪 | Draft PR `#226` 切为 **Ready for Review**，7/7 CI 绿后合入 `rust` 自动发版 |

