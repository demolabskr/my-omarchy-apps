# RAM 사용량 위젯

Omarchy 상단 바에 `RAM 42%`처럼 물리 메모리 사용률을 표시하고 3초마다 갱신합니다. 마우스를 올리면 사용량과 전체 용량이 GiB 단위로 표시됩니다. 사용량은 Linux의 `/proc/meminfo`에서 전체 RAM(`MemTotal`)과 사용 가능한 RAM(`MemAvailable`)의 차이로 계산합니다.

## 설치

Omarchy Shell(Quickshell)과 Linux의 `/proc/meminfo`가 필요합니다. 저장소 루트에서 실행합니다.

```bash
mkdir -p ~/.config/omarchy/plugins
cp -r plugins/demolabskr.ram ~/.config/omarchy/plugins/
omarchy-shell shell reloadPlugins
omarchy bar put demolabskr.ram --after omarchy.weather
```

## 확인

```bash
omarchy plugin validate ~/.config/omarchy/plugins/demolabskr.ram
omarchy agent look plugin ~/.config/omarchy/plugins/demolabskr.ram
```

시계 옆 날씨 아이콘 오른쪽에서 사용률을 확인하고, 위젯에 마우스를 올려 사용량과 전체 용량을 확인합니다.
