# Shure MV7 한국어 음성 명령

기본 상태에서는 Alt + Space가 비활성화되어 있습니다. 사용하려면 `~/.config/hypr/bindings.lua`에서 “Korean voice commands” 줄의 앞부분에 있는 `--`를 지웁니다. 다시 끄려면 같은 줄 앞에 `--`를 붙이고 `hl.unbind("ALT + SPACE")`는 유지합니다. 저장 후 `hyprctl reload`와 `hyprctl configerrors`를 실행합니다. 꺼진 상태에서는 `hyprctl binds -j | grep 'Korean voice commands'`의 출력이 없습니다.

활성화한 뒤 Alt + Space를 누르고 명령 하나를 말한 뒤 같은 키를 다시 누릅니다. 8초 뒤에는 자동으로 녹음이 끝납니다. 녹음은 사용자 런타임 디렉터리에서 처리한 뒤 삭제합니다. USB MV7이 없으면 연결 안내가 뜹니다.

- 안녕 / 안녕하세요 / 안녕하십니까 (화면에 인사 표시)
- 브라우저 열어 / 파일 관리자 열어
- 소리 줄여 / 소리 키워 (5%씩 조절)
- 음소거 / 음소거 해제
- 다음 작업 공간으로 이동 / 이전 작업 공간으로 이동

## 설치

Omarchy의 Lua 기반 Hyprland, 사용자 systemd, PipeWire, WirePlumber, Python 3, pactl, pw-record, notify-send, Dolphin과 whisper-cpp가 필요합니다. 저장소 루트에서 실행합니다.

```bash
set -e
sudo pacman -S --needed whisper-cpp libpulse libnotify pipewire-audio dolphin
dir="$HOME/.local/share/omarchy-voice"
mkdir -p "$dir"
curl -fL https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin -o "$dir/base.tmp"
echo "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe  $dir/base.tmp" | sha256sum -c
mv "$dir/base.tmp" "$dir/base.bin"
install -Dm755 config/voice/omarchy-voice ~/.local/bin/omarchy-voice
cp -p ~/.config/hypr/bindings.lua ~/.config/hypr/bindings.lua.bak-voice-$(date +%s)
grep -qF 'Korean voice commands' ~/.config/hypr/bindings.lua || cat config/voice/bindings.lua >> ~/.config/hypr/bindings.lua
hyprctl reload
hyprctl configerrors
```

사용자 전용 설치에서는 서명을 확인한 Arch ggml 및 whisper-cpp 패키지의 usr 디렉터리를 모델 옆에 풀어 사용할 수 있습니다. 이 경우 x86-64 CPU용 라이브러리를 사용합니다.

## 확인

“안녕”이라고 말하면 “안녕! 잘 들려.”가 표시됩니다. 등록된 명령과 일치하지 않으면 인식한 내용을 최대 60자까지 화면에 표시합니다. 인식 결과가 비어 있으면 마이크 입력 확인 안내가 표시됩니다.

방해 금지 모드에서도 Hyprland 화면 알림으로 녹음 시작과 인식 결과를 표시합니다. `hyprctl notify`가 실패하면 `notify-send`를 사용합니다. `omarchy-shell notifications isDnd`가 `on`일 때 Alt + Space를 누르면 “듣고 있어” 안내가 표시되는지 확인합니다.

`pactl list short sources`에서 Shure MV7 입력을 확인합니다. 시스템 기본 입력도 바꾸려면 `wpctl status`에서 Sources 아래에 있는 MV7 번호를 찾아 `wpctl set-default 번호`를 실행합니다. 단축키로 “소리 줄여”를 말하고 `wpctl get-volume @DEFAULT_AUDIO_SINK@`로 결과를 확인합니다. 오류 기록은 `journalctl --user -u omarchy-voice.service`에서 확인합니다.
