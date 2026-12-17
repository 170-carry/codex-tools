const translations = {
  "Scheduled warm-up": ["定时唤醒", "定期ウォームアップ", "예약 워밍업", "Прогрев по расписанию"],
  "Daily warm-up": ["每天唤醒", "毎日実行", "매일 실행", "Ежедневно"],
  "Local time": ["本地时间", "現地時刻", "현지 시간", "Местное время"],
  "Save": ["保存", "保存", "저장", "Сохранить"],
  "While Codex Tools is running, send one short request each day using the current agy CLI login and default model. This uses quota.": [
    "Codex Tools 运行时，每天用 agy CLI 当前登录的账号和默认模型发送一次简短请求，会消耗额度。",
    "Codex Tools の起動中、毎日 agy CLI の現在のアカウントと既定のモデルで短いリクエストを 1 回送信します。利用枠を消費します。",
    "Codex Tools 실행 중 매일 agy CLI의 현재 계정과 기본 모델로 짧은 요청을 한 번 보냅니다. 할당량이 소모됩니다.",
    "Пока Codex Tools запущен, раз в день отправляется короткий запрос через текущий аккаунт и модель по умолчанию в agy CLI. Расходуется квота."
  ],
  "Request started": ["已发起请求", "リクエスト開始", "요청 시작", "Запрос начат"],
  "Request completed": ["请求已完成", "リクエスト完了", "요청 완료", "Запрос выполнен"],
  "Request failed. Check agy login.": ["请求失败，请检查 agy 安装及登录状态", "失敗しました。agy のログインを確認してください。", "요청 실패. agy 로그인을 확인하세요.", "Ошибка запроса. Проверьте вход в agy."],
  "Location unavailable": ["地区不可用", "地域が対象外です", "지원하지 않는 지역", "Регион не поддерживается"],
  "Account unavailable": ["账号不可用", "アカウントを利用できません", "계정 사용 불가", "Аккаунт недоступен"],
  "Login required": ["需要登录", "ログインが必要です", "로그인 필요", "Требуется вход"],
  "Login unverified": ["登录未验证", "ログイン未確認", "로그인 미확인", "Вход не подтверждён"],
  "More models": ["更多模型", "その他のモデル", "모델 더 보기", "Другие модели"],
  "Remaining": ["剩余", "残り", "남음", "Осталось"],
  "Quota unavailable": ["额度获取失败", "割り当てを取得できません", "할당량 확인 실패", "Квота недоступна"],
  "Refresh failed · cached": ["刷新失败 · 缓存额度", "更新失敗 · キャッシュ", "업데이트 실패 · 캐시", "Сбой обновления · кэш"],
  "Label (optional)": ["备注（可选）", "ラベル（任意）", "이름 (선택)", "Название (необязательно)"],
  "Add Antigravity account": ["添加 Antigravity 账号", "Antigravity アカウントを追加", "Antigravity 계정 추가", "Добавить аккаунт Antigravity"],
  "Search Antigravity accounts": ["搜索 Antigravity 账号", "Antigravity アカウントを検索", "Antigravity 계정 검색", "Поиск аккаунтов Antigravity"],
  "Authorize with Google": ["通过 Google 授权", "Google で認証", "Google로 인증", "Авторизация через Google"],
  "Waiting for Google authorization…": ["等待 Google 授权…", "Google の認証を待っています…", "Google 인증 대기 중…", "Ожидание авторизации Google…"],
  "Open authorization": ["打开授权页面", "認証ページを開く", "인증 페이지 열기", "Открыть авторизацию"],
  "Copy authorization link": ["复制授权链接", "認証リンクをコピー", "인증 링크 복사", "Копировать ссылку"],
  "Copied": ["已复制", "コピーしました", "복사됨", "Скопировано"],
  "Antigravity restarted with the selected account.": ["已切换账号并重启 Antigravity。", "選択したアカウントで Antigravity を再起動しました。", "선택한 계정으로 Antigravity를 다시 시작했습니다.", "Antigravity перезапущен с выбранным аккаунтом."],
  "Add your first Antigravity account": ["添加第一个 Antigravity 账号", "最初の Antigravity アカウントを追加", "첫 Antigravity 계정 추가", "Добавьте первый аккаунт Antigravity"],
  "No local Antigravity usage recorded yet": ["暂无本地 Antigravity 用量记录", "ローカルの Antigravity 使用履歴はまだありません", "로컬 Antigravity 사용 기록이 아직 없습니다", "Локальных записей использования Antigravity пока нет"],
  "Antigravity credentials JSON": ["Antigravity 凭据 JSON", "Antigravity 認証情報 JSON", "Antigravity 자격 증명 JSON", "JSON учётных данных Antigravity"],
  "Antigravity credentials files": ["Antigravity 账号文件", "Antigravity アカウントファイル", "Antigravity 계정 파일", "Файлы аккаунтов Antigravity"],
  "Export all": ["导出全部", "すべてエクスポート", "전체 내보내기", "Экспортировать все"],
  "Exporting…": ["导出中…", "エクスポート中…", "내보내는 중…", "Экспорт…"],
  "Export account": ["导出账号", "アカウントをエクスポート", "계정 내보내기", "Экспортировать аккаунт"],
  "Accounts exported": ["已导出账号", "アカウントをエクスポートしました", "계정을 내보냈습니다", "Аккаунты экспортированы"],
} as const;

export function antigravityText(locale: string) {
  const index = ["zh-CN", "ja-JP", "ko-KR", "ru-RU"].indexOf(locale);
  return (key: keyof typeof translations): string => index < 0 ? key : translations[key][index];
}
