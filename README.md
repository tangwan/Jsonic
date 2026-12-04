<p align="center">
  <b>简体中文</b> · <a href="./README.en.md">English</a>
</p>

<p align="center">
  <img src="./assets/readme/hero.svg" width="100%" alt="Jsonic:用 Rust 和 Tauri 2 编写的低内存、低 CPU 的大 JSON 格式化工具,展开哪里才读哪里">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="许可证 Apache-2.0">
  <img src="https://img.shields.io/badge/version-0.5.0-orange" alt="版本 0.5.0">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="平台:macOS、Windows 与 Linux">
  <img src="https://img.shields.io/badge/built%20with-Rust%20%C2%B7%20Tauri%202-orange" alt="基于 Rust 和 Tauri 2 构建">
</p>

![Jsonic 界面预览(深色主题,示例数据):左侧是请求分组侧栏与设置入口;顶部一行是等宽多标签栏与单行工具栏,依次是格式化、去转义、压缩、折叠、展开、复制、发送请求、保存请求和搜索框;中间左侧为输入区,右侧为展开后的 JSON 树,展示普通搜索命中与带主题色边框的当前命中高亮;底部状态栏与侧栏底栏齐平,显示搜索进度、文件名和大小](./assets/readme/screenshot-dark.png)

## 它是什么

Jsonic 是一个桌面端的 JSON 查看与格式化工具。把一段 JSON 粘贴进来、拖一个文件进来,或者发一个请求,它会用树形视图展示出来,支持搜索、折叠、复制和压缩,界面有简体中文和英文两种。

它主要为**大文件**设计。多数工具会把整个文件解析成一棵树放在内存里,Jsonic 不这样做:文件留在磁盘上,你展开哪一层,它才读那一层。

## 实测数据

以下数字来自一台 Apple M1 Pro(10 核、32 GB 内存)上的 macOS 实测,2026-11-29 用当前代码测得,文件已在系统缓存中。换一台机器、或者文件还在磁盘上没进缓存,结果会不同。

| 场景 | 结果 |
| --- | --- |
| 打开 2 GB 文件(首屏 200 行) | 0.06 毫秒,读 30 KB |
| 应用整体内存(含界面) | 空载约 90 MB;打开 2 GB 文件并显示首屏后约 111 MB |
| 通读 2 GB 文件 | 约 4.0 秒 |
| 格式化 2 GB 到文件 | 约 5.3 秒 |
| macOS 安装包 | 2.65 MB |

打开文件后多出的约 21 MB 在界面进程里,对应界面上已经展开的那部分节点;Rust 主进程稳定在 31 MB,通读整个文件之后也没有变化。

有一点容易误会:用 `ps` 这类工具看到的常驻内存(RSS)会接近文件大小,那是系统映射进来的文件页,系统缺内存时会回收,不挤占其他程序。真正占着的内存要看物理足迹(footprint),上表里的「应用整体内存」统计的就是它。

内存用 `scripts/measure_app_memory.sh` 测量,吞吐量用 `crates/jsonic-core/examples/` 下的基准程序测量。

## 为什么省内存

<img src="./assets/readme/how-it-works.svg" width="100%" alt="三个步骤:原文留在磁盘不整块读进内存;展开时才扫描,子容器一打开就拿到位置;界面每次只取一页 200 行,只渲染看得见的部分">

核心是一个只读的 JSON 扫描器,在 [crates/jsonic-core](crates/jsonic-core) 里。它可以直接在内存映射的文件上工作,不需要先把文件读进内存,也不会为每个节点建一份完整的数据。子容器一打开,它就能报出这个容器的位置,所以从根走到很深的一层,不必把外面几层扫完。

## 功能

- **一个输入区**:粘贴 JSON、带转义的 JSON、curl 命令或一个 http(s) 地址,都在这里。「格式化」「去转义」「发送请求」「保存请求」都针对输入区的内容。
- **格式化**:把输入区的 JSON 展开成树。被当成字符串包起来的多层转义 JSON 会自动去转义(最多 5 层)。单行视图下点它回到树视图。
- **去转义**:只把输入区里包在字符串中的转义 JSON 剥出来,结果放回输入区,不展开。要展开成树,再点「格式化」。
- **发请求**:输入区是一个 http(s) 地址就按 GET 发送,是一条 curl 命令就按命令发送,都点「发送请求」。非 GET 请求会先让你确认。响应边下载边写入文件,不占内存。请求会自动跟随重定向。
- **保存请求**:请求可以按分组保存。点左侧保存的请求,地址或 curl 命令会填回输入区,再点「发送请求」才会发送。
- **按需加载**:树每次只取一页 200 行,滚到底部自动加载下一页。「展开」每次往下展开一层,节点总数超过 20 万会停下并提示。
- **折叠**:点对象或数组前面的加减号方块展开和折叠,「折叠」一次收起全部并回到顶部。子项超过一页的容器,要等后面的分页都取完才显示结束括号。
- **搜索**:按字面量、正则或忽略大小写搜索。回车或「下一个」跳到下一处,Shift+回车或「上一个」跳到上一处。折叠着的内容也能搜到,跳转时会自动展开它所在的路径;当前命中行用半透明底色与主题色边框标注,不遮挡原有语法高亮。改了关键词或搜索选项之后,再点「上一个 / 下一个」会按新条件重新搜索。
- **压缩**:把结果区换成单行视图,不写剪贴板。单行视图只预览开头 64 KB。
- **复制**:把格式化后的 JSON 写进剪贴板;单行视图下复制的是完整的单行结果。结果不超过 50 MB 时进剪贴板,更大的只保存到文件。
- **复制单个节点**:鼠标在某个对象或数组那一行上停 1 秒,行尾出现「复制」,点它只复制这一个节点的完整 JSON,不需要先展开。
- **界面**:简体中文 / 英文切换、多标签(各标签独立状态提示,支持 `⌘N` / `Ctrl+N` 新建标签、`⌘W` / `Ctrl+W` 关闭当前标签以及标签右键批量关闭)、深色 / 浅色 / 跟随系统(原生窗口标题栏同步跟随)、5 种主题色、可拖动的分割线,会记住上次的窗口大小。启动时会自动检查 GitHub 是否有新版本并在设置里提示,设置中也能查看版本号与项目主页。

## 安装

到 [Releases](https://github.com/tangwan/Jsonic/releases/latest) 下载安装包:

- **macOS**:Apple 芯片下载 `*_aarch64.dmg`,Intel 芯片下载 `*_x64.dmg`。
- **Windows**:`.msi` 或 `.exe` 安装程序。
- **Linux (x86_64)**:`.deb`(Debian / Ubuntu)、`.rpm`(Fedora / RHEL)或 `.AppImage`(通用,赋予可执行权限后直接运行)。

macOS 与 Windows 安装包没有签名,第一次打开会被系统拦截:

- macOS:将 Jsonic 拖进「应用程序」后,在终端执行 `xattr -dr com.apple.quarantine /Applications/Jsonic.app` 清除隔离属性,再正常打开。
- Windows:出现「已保护你的电脑」时,点「更多信息」,再点「仍要运行」。
- Linux AppImage:先执行 `chmod +x Jsonic_*.AppImage`,再运行。

## 从源码构建

**准备环境**:安装 [Rust](https://rustup.rs/) 和 [Node.js](https://nodejs.org/)(自带 npm)。macOS 需要 Xcode 命令行工具;Windows 需要 Visual Studio 的 C++ 生成工具和 WebView2;Linux(Debian / Ubuntu)需要 `libwebkit2gtk-4.1-dev`、`libayatana-appindicator3-dev`、`librsvg2-dev`、`patchelf`、`libxdo-dev`、`libssl-dev` 等 Tauri 2 构建依赖。

```bash
git clone https://github.com/tangwan/Jsonic.git
cd Jsonic

./build.sh
./start.sh
```

`build.sh` 会检查工具链、跑测试、编译并打包;`start.sh` 以开发模式启动,改代码后自动刷新。

Windows 上双击 `build.bat` 和 `start.bat`,作用相同。

打包完成后,安装包在 `target/release/bundle/` 下对应格式的子目录里(macOS 在 `dmg/`,Windows 在 `msi/` 与 `nsis/`,Linux 在 `deb/`、`rpm/` 与 `appimage/`)。`.sh` 脚本要在终端里执行,双击会用编辑器打开。

## 已知限制

下面这些是使用前应该知道的:

- **只能查看,不能编辑。** 改了 JSON 之后需要重新打开。
- **大文件上的搜索定位较慢。** 搜索本身是通读一遍文件,之后每跳到一处命中都要重新定位一次,目标越靠后越慢。
- **落在分隔符上的搜索命中没有对应的行。** 括号、逗号、冒号上命中的那一处会提示「没有对应的树节点」,按「下一个」继续跳。
- **英文界面下的部分报错仍是中文。** JSON 语法错误和请求失败的提示来自底层,目前只有中文。
- **复制单个节点只支持对象和数组。** 字符串、数字、布尔值、null 这些行上没有复制按钮;单个节点格式化后超过 50 MB 时会报错,不会另存到文件。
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

运行测试:`cargo test --workspace` 测核心库,`npm test` 测界面里不依赖界面的判断逻辑。

```bash
cargo test --workspace
npm test
```

## 许可证

[Apache-2.0](LICENSE)
