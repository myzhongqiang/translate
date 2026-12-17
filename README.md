# translate · 直播实时字幕翻译

把直播流实时识别、翻译成简体中文字幕并烧录进画面，输出 HLS 订阅给播放器（Threadfin / TiviMate / APTV 等）使用。

- 语音识别：SenseVoice（常驻，中文/粤语/英文）/ Whisper（可选）
- 在线翻译：微软 Translator / 火山引擎 / 谷歌 / 腾讯云 / 小牛翻译，网页里填密钥、按频道选服务，失败自动切换兜底
- 首页额度计数：密钥页填了哪个服务，首页就显示哪个的额度（微软/火山本月 200 万字符、腾讯本月用量与估算费用、小牛今日 20 万字符）
- Intel 核显 VAAPI 硬解 + 硬编（群晖 N100 实测），无核显自动回退 CPU
- 只在有人拉流时才翻译，无人观看自动停播省资源
- 字幕样式、输出分辨率、同时识别频道数等都在网页管理页调整

## 最新更新 v1.0.0（2026-12-17）

- **上下文翻译，提高字幕准确性**：每频道保留上一句原文作翻译上下文，字幕只显示当前句，指代/省略译得对；一句话被分片切断时断句合并翻译，不再各译一半；译文太长尾句优先显示，不从头硬截；按频道锁定识别语言（粤语/英文），识别前裁静音减少音乐段幻听
- **多分片并行预取**：最多 4 个分片同时下载、按顺序交付，首分片不等后续；单片失败跳过继续，不卡死。弱网/限速线路下冷启动和稳态明显改善
- **源站多档智能选档**：按输出分辨率选最接近的一档拉流，不盲目拉最高档，省带宽、少卡顿
- **HTTPS 反向代理适配**：经反代访问时订阅和管理页链接自动生成 https 地址，HTTP 直连保持不变
- **同时识别频道数可调**：网页里设置 1–4 个频道同时语音识别，超出排队，多频道同看不再互相拖慢
- **冷启动优化**：播放列表秒开，分片快速重试，源站异常自动兜底
- **翻译兜底链**：微软 → 火山 → 阿里 → 华为 → 彩云 → DeepL → MyMemory → 谷歌 → 腾讯 → 小牛自动切换（共 10 个平台，密钥页彩色列表管理），谷歌限流熔断，全部失败显示原文；翻译缓存 + 连接复用
- **VAAPI 硬解 + 硬编**：Intel 核显解码、缩放、编码全走 GPU，失败自动回退 CPU
- **首页额度计数**：填了哪个翻译服务就显示哪个的额度用量
- Docker Hub 镜像：`zsq00/translate:latest` 与 `zsq00/translate:v1.0.0` 为同一最新版，旧版本标签保留

## 截图

<img src="screenshots/ui.svg" width="320" alt="管理页首页：频道、翻译额度计数"> <img src="screenshots/subtitle.svg" width="480" alt="实时翻译字幕效果">

## 快速部署（Docker Hub 镜像）

```bash
docker pull zsq00/translate:latest
```

`docker-compose.yml` 示例（群晖 / 任意 Docker 主机）：

```yaml
services:
  translate:
    image: zsq00/translate:latest
    container_name: translate_iptv
    restart: unless-stopped
    ports:
      - "1239:8080"
    environment:
      HWACCEL: "vaapi"   # Intel 核显硬解硬编；无核显删掉这行走 CPU
      SUB_PORT: "1239"   # 订阅链接里显示的端口，与上面映射一致
    devices:
      - /dev/dri:/dev/dri
    volumes:
      - ./data:/data
```

启动后：

- 管理页：`http://<主机IP>:1239/`，先在设置里设管理员密码，再到密钥页填翻译服务密钥、添加频道
- 订阅：`http://<主机IP>:1239/sub.m3u`，填进播放器即可

频道、密钥、设置都保存在挂载的 `data` 目录里，镜像本身不含任何频道和密钥。

## 从源码构建

```bash
docker build -t translate .
```

字体（Noto Sans SC）、SenseVoice 模型和 Whisper 模型都在构建时自动下载，仓库里不放二进制文件。

## 说明

- 翻译密钥请在管理页填写，不要写进 compose 或提交到仓库
- 微软 Translator F0、火山引擎机器翻译每月各有 200 万字符免费额度，个人使用一般够用
