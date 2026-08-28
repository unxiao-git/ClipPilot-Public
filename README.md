# ClipPilot

ClipPilot 是一个 Windows 便携式桌面小工具，用于保存和复用剪贴板内容，整理常用文字，并在工作过程中使用今日小黑板。

它面向个人使用，不需要登录，不收费，也不会把剪贴板内容上传到云端。

## 功能

- 剪贴板历史：记录文字和图片剪贴板，支持搜索、预览、复制和删除。
- 常用文字：把常用内容收藏起来，支持编辑、删除和多选标签。
- 标签：为常用内容添加、重命名、删除标签。
- 连续复制：开启后连续复制时保持窗口可用，方便连续处理内容。
- 今日小黑板：编辑、组合和保存临时工作内容；切换到小黑板后复制的文字会进入今日检测流。
- 今日检测流：搜索当天复制内容，点击条目复制时不会隐藏窗口。
- 按需悬浮：在小黑板中打开悬浮工作区，在查看下方资源时仍可编辑、复制或返回上方工作区；切换其他标签后会自动收起。
- 快捷键：`Ctrl+1`、`Ctrl+2`、`Ctrl+3` 分别切换历史、常用和小黑板。
- 快捷键设置：点击录入框后直接按组合键；保存前检测是否被占用，冲突时不会保存。
- 开机自启：可在设置中开启或关闭当前 Windows 用户的开机自动启动。
- 系统托盘：关闭主窗口后仍可从托盘重新打开或退出程序。

## 下载和首次使用

1. 在 GitHub 的 **Releases** 页面下载最新的 `ClipPilot-portable-<版本>-win-x64.zip`。
2. 把 zip 解压到一个允许当前用户写入的目录，例如个人工具目录或 U 盘目录。
3. 双击解压目录中的 `ClipPilot.exe` 启动。
4. 不要只复制 exe；请保持 exe 和旁边的运行时目录一起移动。

当前发布形式是便携版压缩包，不需要安装器。发布版使用 Windows GUI 子系统，正常启动不会弹出 CMD 控制台窗口。

## 便携数据位置

所有运行时数据都保存在 `ClipPilot.exe` 同级目录，不会自动改写到用户配置目录：

```text
ClipPilot-portable/
├─ ClipPilot.exe
├─ README.txt
├─ config/                  配置和快捷键
├─ data/                    SQLite 历史、收藏和小黑板数据
├─ assets/clipboard-images/ 剪贴板图片
└─ logs/                    运行诊断日志
```

便携目录必须可写。若目录不可写，程序会显示原生启动提示并停止启动；请把整个目录移动到可写位置后重试。整个目录移动到另一处后，历史、图片和配置会随目录继续使用。

## 常用快捷键和操作

| 操作 | 默认方式 | 说明 |
| --- | --- | --- |
| 切换历史 | `Ctrl+1` | 顶部标签快速切换 |
| 切换常用 | `Ctrl+2` | 顶部标签快速切换 |
| 切换小黑板 | `Ctrl+3` | 顶部标签快速切换 |
| 呼出窗口 | `Ctrl+Shift+V` | 可在设置中重新录入；保存前会检测冲突 |
| 复制历史内容 | 点击文字预览 | 点击卡片空白区域不会误复制 |
| 送到小黑板 | 点击“送到小黑板” | 内容会进入今日工作区或今日检测流 |
| 设置开机自启 | 设置抽屉 | 保存后同步当前便携 exe 路径 |

在搜索框或文本输入框中输入时，`Ctrl+1/2/3` 不会抢占输入。

## 系统要求

- Windows 64 位桌面系统。
- Tauri 桌面壳需要 Windows WebView2 Runtime。
- 便携目录需要当前用户拥有创建和修改文件的权限。

如果程序提示目录不可写，请移动整个 `ClipPilot-portable` 文件夹，不要把数据目录改到其他位置。

## 开发和构建

开发环境需要 Node.js、npm、Rust 工具链，以及 Windows WebView2 Runtime。安装依赖并启动开发模式：

```powershell
npm install
npm run tauri dev
```

仅构建前端：

```powershell
npm run build
```

生成便携版目录和压缩包：

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-portable.ps1
```

打包输出：

- `portable-dist/ClipPilot-portable/`：本地解压测试目录。
- `portable-dist/ClipPilot-portable-<版本>-win-x64.zip`：上传到 GitHub Release 的文件。

源码仓库不提交 exe、zip、`portable-dist/`、`dist/`、Rust 构建目录或运行时数据。GitHub Release 只上传版本化 zip。

## 项目结构

```text
src/                   React + TypeScript 界面
src-tauri/src/         Rust 桌面、剪贴板、配置、数据库和托盘逻辑
src-tauri/icons/       应用图标
scripts/               构建和发布检查脚本
```

## 验证

- `npm run check:repository`：确认本地数据、内部资料和构建产物没有被 Git 跟踪。
- `node .\scripts\test-release-assets.mjs`：检查 Windows 发布入口和应用图标资源。

## 隐私和数据边界

ClipPilot 只在本机读取剪贴板并把数据保存到便携目录，不提供云同步、账号系统或远程上传功能。剪贴板历史、图片、收藏、小黑板数据和日志都由用户自行管理；发布前请确认不要把这些目录或文件加入 Git。

## 当前限制

- 当前发布版本面向 Windows，不提供 macOS 或 Linux 包。
- 当前发布形式是便携 zip，不提供安装器和自动更新。
- 运行目录不可写时程序不会改用用户配置目录，而是提示移动整个便携目录。
- 当前功能不包含云同步、登录、多设备同步和在线协作。

## 许可证

本项目使用 [MIT License](LICENSE)。