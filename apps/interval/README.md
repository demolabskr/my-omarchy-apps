# Interval · Omarchy

Windows용 Interval을 Omarchy로 옮긴 휴식 타이머입니다. 기존 C++ 타이머, 사용 이력, 시세 파서와 한국어 휴식 문구를 재사용합니다.

- 기본 50분마다 전체 화면으로 휴식을 알립니다. 설정에서 1–240분을 선택할 수 있습니다.
- **다시 시작**으로 새 간격을 시작하고, **5분 뒤 알림**이나 `Esc`로 잠시 미룹니다.
- 트레이에서 남은 시간을 보고 설정, 휴식 시작, 일시 정지, 사용 현황판을 엽니다. 설정 창을 닫아도 타이머는 계속 실행됩니다.
- Hyprland의 화면 잠금 알림과 logind의 절전 알림으로 타이머를 보류하고 복귀하면 이어갑니다.
- 사용 현황판은 날짜별 기록과 최근 7일을 표시합니다. 이력은 `~/.local/share/interval/activity-v1.tsv`에 로컬로 저장합니다.
- 휴식 화면에서 공개 BTC/USDT·BTC/KRW 가격과 최근 7일 차트를 확인할 수 있습니다. 시세 요청에는 계정과 API 키가 필요하지 않습니다.

## 빌드와 실행

Arch 패키지 `qt6-base`, `qt6-declarative`, `qt6-svg`, `qt6-wayland`, `layer-shell-qt`, `wayland`, CMake와 C++17 컴파일러가 필요합니다.

```sh
bin/test
cmake --install build --prefix ~/.local
~/.local/bin/interval
```

`interval --background`는 창 없이 트레이에서 시작합니다. 이미 실행 중이면 다른 프로세스를 띄우지 않고 기존 앱을 엽니다. `interval --activity`는 현황판을 엽니다. 로그인 자동 시작은 설정에서 제어합니다.

Wayland 잠금 이벤트는 Hyprland의 [공개 잠금 알림 프로토콜](https://github.com/hyprwm/hyprland-protocols/blob/main/protocols/hyprland-lock-notify-v1.xml)을 사용합니다. 원본 앱 및 코어는 MIT 라이선스이고, 휴식 화면의 샌드박스 어그로체에는 [동봉한 별도 라이선스](assets/SB_Aggro_Font_license.pdf)가 적용됩니다.
