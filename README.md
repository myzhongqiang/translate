# translate · 直播实时字幕翻译

把直播流实时识别、翻译成简体中文字幕并烧录进画面，输出 HLS 订阅给播放器（Threadfin / TiviMate / APTV 等）使用。

- 语音识别：SenseVoice（常驻，中文/粤语/英文）/ Whisper（可选）
- 在线翻译：微软 Translator / 火山引擎 / 谷歌 / 腾讯云 / 小牛翻译，网页里填密钥、按频道选服务，失败自动切换兜底
- 首页额度计数：密钥页填了哪个服务，首页就显示哪个的额度（微软/火山本月 200 万字符、腾讯本月用量与估算费用、小牛今日 20 万字符）
- Intel 核显 VAAPI 硬解 + 硬编（群晖 N100 实测），无核显自动回退 CPU
- 只在有人拉流时才翻译，无人观看自动停播省资源
- 字幕样式、输出分辨率、同时识别频道数等都在网页管理页调整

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
