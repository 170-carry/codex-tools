const copy = {
  "en-US": {
    title: "Antigravity models in Codex",
    installed: "agy detected",
    missing: "agy required",
    hint: "Bind Codex to the local proxy and restart Codex. Gemini 4 Hydrogen and Neon use the account signed in to agy.",
    setup: "Install the official Antigravity CLI and sign in, then start the local proxy.",
  },
  "zh-CN": {
    title: "在 Codex 中使用 Antigravity 模型",
    installed: "已检测到 agy",
    missing: "需安装 agy",
    hint: "绑定本机反代并重启 Codex 后，即可选择 Gemini 4 Hydrogen 或 Neon。调用使用 agy 当前登录的账号。",
    setup: "安装官方 Antigravity CLI 并登录后，启动本机反代。",
  },
  "ja-JP": {
    title: "Codex で Antigravity モデルを使用",
    installed: "agy を検出",
    missing: "agy が必要",
    hint: "ローカルプロキシに Codex を接続し、再起動してください。Gemini 4 Hydrogen と Neon は agy のログインアカウントを使用します。",
    setup: "公式 Antigravity CLI をインストールしてログインし、ローカルプロキシを起動してください。",
  },
  "ko-KR": {
    title: "Codex에서 Antigravity 모델 사용",
    installed: "agy 감지됨",
    missing: "agy 필요",
    hint: "Codex를 로컬 프록시에 연결하고 다시 시작하세요. Gemini 4 Hydrogen과 Neon은 agy에 로그인한 계정을 사용합니다.",
    setup: "공식 Antigravity CLI를 설치하고 로그인한 뒤 로컬 프록시를 시작하세요.",
  },
  "ru-RU": {
    title: "Модели Antigravity в Codex",
    installed: "agy обнаружен",
    missing: "Требуется agy",
    hint: "Подключите Codex к локальному прокси и перезапустите его. Gemini 4 Hydrogen и Neon используют аккаунт, открытый в agy.",
    setup: "Установите официальный Antigravity CLI, войдите в аккаунт и запустите локальный прокси.",
  },
};

export function agyCopy(locale: string) {
  return copy[locale as keyof typeof copy] ?? copy["en-US"];
}
