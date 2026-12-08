# Douyin Web Desktop

把抖音网页版（www.douyin.com）包装成 Windows 桌面窗口：**一个 2 MB 的 exe，解压双击即用**。

不是抖音官方客户端，不修改抖音服务端。

---

## 下载

**[⬇ Douyin-Web-Desktop-Portable.zip](https://github.com/yloong0116-png/douyin-web-desktop/releases/latest)**（约 1.2 MB）

解压 → 双击 `DouyinLaunch.exe` → 扫码登录。

**依赖**：系统自带的 Edge WebView2 运行时。Win11 自带；Win10 若提示缺失，装一次 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) 即可。

**注意**：与 1.x（Chrome 内核）不同，2.0 首次使用需要重新扫码登录一次。

## 功能

- **下载面板**：六类资源（视频/图文、原声、封面、音乐封面、头像、文案），跨页面锁定当前作品——详情页、主页浮层、搜索页、关注页、朋友页都能认；认不出来就明确拒绝，不会下成别的作品
- **播放增强**：跳过直播、去广告、自动最高画质、倍速与画质解锁、播放统计
- **导航精简**：只留 精选 / 推荐 / 关注 / 朋友 / 我的 / 直播，隐藏 AI抖音 / 放映厅 / 短剧 / 小游戏
- **悬浮控制**：左上角返回 + 一键刷新（鼠标靠近才显现），右下角下载入口
- **单实例**：重复双击不会开第二个窗口

## 数据和下载位置

| 内容 | 位置 |
|---|---|
| 登录态 / 配置 / 日志 | `%LOCALAPPDATA%\DouyinWebDesktop` |
| 视频 / 图片 / 音频 | `D:\Media\Douyin`（默认，下载面板里可改） |

想让数据跟着程序走：在 exe 同级建一个空的 `data` 文件夹即可。

**分享给他人前，确认包内没有 `data` 文件夹**，否则会把你的登录态一起发出去。

## 已知问题

### 长时间运行内存高（Chromium 侧，不是本工具的泄漏）

连续用几小时后渲染进程会涨到数 GB。刷一次页面（左上角刷新按钮或 F5）能回收 1.5–2.5 GB，登录态不受影响。

已测到的证据：JS Heap 稳定在 230–280 MB（连刷 50 个视频无累积）、DOM 节点一次性跃升后恒定、F5 后大幅回落。高度疑似 Chromium 内部网络记录随请求累积（SPA 主 frame 不导航的场景），但**未取得对象级证据**，所以只写「高度疑似」。

实际建议：长时间用之后刷一次，或每 2–3 小时重启一次。

### 返回上一页会整页重载

抖音主文档带 `Cache-Control: no-store`，浏览器无法缓存页面，跨文档返回必然重新请求。彻底解决需要把 `/user/` 的进出改成站内 SPA 路由，未做。

### 刚滑动就点下载会提示「视频切换中」

新视频的播放器和地址还没就位时无法锁定作品，脚本会在 400 ms 后自动重试一次。这是故意的保守——宁可等一下，也不下错成上一条。

## 从 1.x 到 2.0

1.x 是 Node + Playwright 拉起 Chrome：启动要握手，宿主常驻约 190 MB，包体 242 MB。

2.0 换成 Rust + WebView2：

- 宿主进程 7 MB，包体从 242 MB 降到 1.2 MB
- 不再经过 Playwright，也就没有它强制开启的 CDP 网络记录
- 用户脚本**原样注入**（10 个 + nav.js），功能没有删减
- `GM_xmlhttpRequest` 由 Rust 侧做跨域桥接

代价：换内核要重新登录一次、依赖系统 WebView2、没有 Chrome 的 CDP 那么好调试。

## 源码结构

| 路径 | 内容 |
|---|---|
| `src-launcher/` | Rust 启动器：WebView2 宿主、脚本注入、下载、GM 跨域桥接 |
| `app/userscripts/` | 用户脚本，按文件名排序注入（`00-*` 走 early 批） |
| `app/launcher/nav.js` | 页面内返回 / 刷新 |
| `scripts/build-portable.ps1` | 一键编译 + 打包 + 生成 SHA256 |

```powershell
cargo build --release --manifest-path src-launcher\Cargo.toml
powershell -File scripts\build-portable.ps1
```

需要 Rust 工具链和系统 WebView2 运行时。

## 许可

本项目自有代码 MIT；内置的第三方用户脚本各自保留原许可证与作者信息。
