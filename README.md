<p align="center">
  <img src="./assets/readme/hero.svg" width="100%" alt="Jsonic:用 Rust 和 Tauri 2 编写的低内存、低 CPU 的大 JSON 格式化工具,展开哪里才读哪里">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="许可证 Apache-2.0">
  <img src="https://img.shields.io/badge/version-0.1.0%20%C2%B7%20%E5%8E%9F%E5%9E%8B%E9%98%B6%E6%AE%B5-orange" alt="版本 0.1.0,原型阶段">
  <img src="https://img.shields.io/badge/platform-macOS%20tested%20%7C%20Windows%20untested-inactive" alt="平台:macOS 已验证,Windows 未测试">
  <img src="https://img.shields.io/badge/built%20with-Rust%20%C2%B7%20Tauri%202-orange" alt="基于 Rust 和 Tauri 2 构建">
</p>

![Jsonic 界面预览(深色主题,示例数据):左侧是请求分组,中间是粘贴的原始 JSON,右侧是展开后的树](./assets/readme/screenshot-dark.png)

## 它是什么

Jsonic 是一个桌面端的 JSON 查看与格式化工具。把一段 JSON 粘贴进来、拖一个文件进来,或者发一个请求,它会用树形视图展示出来,支持搜索、折叠、复制和压缩。

它主要为**大文件**设计。多数工具会把整个文件解析成一棵树放在内存里,Jsonic 不这样做:文件留在磁盘上,你展开哪一层,它才读那一层。

## 实测数据

以下数字来自一台 Apple M1 Pro(10 核、32 GB 内存)上的 macOS 实测,文件已在系统缓存中。换一台机器、或者文件还在磁盘上没进缓存,结果会不同。

| 场景 | 结果 |
| --- | --- |
| 打开 2 GB 文件(首屏 200 行) | 0.06 毫秒,读 30 KB |
| 应用整体内存(含界面) | 空载 87 MB;打开 2 GB 文件并显示首屏后 103 MB |
| 通读 2 GB 文件 | 约 3.9 秒 |
| 格式化 2 GB 到文件 | 约 5.7 秒 |
| macOS 安装包 | 2.64 MB |

打开文件后多出的约 16 MB 在界面进程里,对应界面上已经展开的那部分节点;Rust 主进程稳定在 31 MB,通读整个文件之后也没有变化。

有一点容易误会:用 `ps` 这类工具看到的常驻内存(RSS)会接近文件大小,那是系统映射进来的文件页,系统缺内存时会回收,不挤占其他程序。真正占着的内存要看物理足迹(footprint),上表里的「应用整体内存」统计的就是它。

内存用 `scripts/measure_app_memory.sh` 测量,吞吐量用 `crates/jsonic-core/examples/` 下的基准程序测量。

## 为什么省内存

<img src="./assets/readme/how-it-works.svg" width="100%" alt="三个步骤:原文留在磁盘不整块读进内存;展开时才扫描,子容器一打开就拿到位置;界面每次只取一页 200 行,只渲染看得见的部分">

核心是一个只读的 JSON 扫描器,在 [crates/jsonic-core](crates/jsonic-core) 里。它可以直接在内存映射的文件上工作,不需要先把文件读进内存,也不会为每个节点建一份完整的数据。子容器一打开,它就能报出这个容器的位置,所以从根走到很深的一层,不必把外面几层扫完。

## 功能

- **格式化**:粘贴 JSON 一键展开成树;被当成字符串包起来的多层转义 JSON 会自动去转义(最多 5 层)。
- **发请求**:输入 URL 发 GET,或者直接粘贴一条 curl 命令。非 GET 请求会先让你确认。响应边下载边写入文件,不占内存。
- **保存请求**:请求可以按分组保存,下次点一下就重新发送并刷新结果。
- **按需加载**:树每次只取一页 200 行,滚到底部自动加载下一页。「展开」每次往下展开一层,节点总数超过 20 万会停下并提示。
- **搜索**:按字面量、正则或忽略大小写搜索。回车跳到下一处,Shift+回车跳到上一处。
- **复制与压缩**:复制格式化后的 JSON,或压缩成单行。结果不超过 50 MB 时进剪贴板,更大的只保存到文件。
- **界面**:多标签、深色 / 浅色 / 跟随系统、5 种主题色、可拖动的分割线,会记住上次的窗口大小。

## 从源码构建

目前还没有发布安装包,需要自己构建。

**准备环境**:安装 [Rust](https://rustup.rs/) 和 [Node.js](https://nodejs.org/)(自带 npm)。macOS 需要 Xcode 命令行工具;Windows 需要 Visual Studio 的 C++ 生成工具和 WebView2。

```bash
git clone https://github.com/tangwan/Jsonic.git
cd Jsonic

./build.sh
./start.sh
```

`build.sh` 会检查工具链、跑测试、编译并打包;`start.sh` 以开发模式启动,改代码后自动刷新。

Windows 上双击 `build.bat` 和 `start.bat`,作用相同。

打包完成后,macOS 的安装包在 `target/release/bundle/dmg/` 下。`.sh` 脚本要在终端里执行,双击会用编辑器打开。

## 已知限制

项目还在原型阶段,下面这些是使用前应该知道的:

- **只在 macOS 上验证过。** Windows 的构建脚本和图标已经准备好,但没有在 Windows 上编译和运行过。
- **只能查看,不能编辑。** 改了 JSON 之后需要重新打开。
- **大文件上的搜索定位较慢。** 搜索本身是通读一遍文件,之后每跳到一处命中都要重新定位一次,目标越靠后越慢。
- **已加载的部分会留在内存里。** 按需加载避免了整块读入,但已经展开的节点会一直留在界面进程里,直到关闭标签。「展开」的 20 万节点上限就是为了防止单个标签占用过多内存。
- **保存的请求是明文存储的。** curl 命令里的鉴权头会原样保存在本机的配置文件中。
- **没有测过的情况**:文件不在系统缓存里时的冷读取,以及核数较少的机器上的表现。

## 项目结构

- `crates/jsonic-core/`:只读扫描、格式化、搜索、去转义;纯 Rust,不依赖界面
- `crates/jsonic-net/`:解析 curl 命令、执行 HTTP 请求
- `src-tauri/`:桌面应用与前后端通信的命令
- `src/`:Vue 3 界面
- `scripts/`:构建脚本与内存测量脚本
- `assets/readme/`:README 用图

运行测试:

```bash
cargo test --workspace
```

## 许可证

[Apache-2.0](LICENSE)
