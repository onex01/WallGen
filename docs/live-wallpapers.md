# Живые обои на Linux и Windows

`wallgen-live` рисует те же обои, что и редактор, прямо на рабочем столе.

```bash
wallgen-live --recipe ~/.config/wallgen/live.toml
```

Кнопка «Сохранить рецепт для обоев» во вкладке «Живые обои» кладёт файл
в `~/.config/wallgen/live.toml`.

## Linux

### X11 — работает везде

Окно помечается как `_NET_WM_WINDOW_TYPE_DESKTOP` и `_NET_WM_STATE_BELOW`,
поэтому оконный менеджер кладёт его на уровень обоев, под иконки.

Проверено на Xfce, KDE, MATE, Cinnamon, i3.

```bash
DISPLAY=:0 wallgen-live --recipe ~/.config/wallgen/live.toml
```

### Wayland

| Композитор | Статус |
|---|---|
| Sway, Hyprland, river, labwc (wlroots) | Работает через layer-shell-слой `background` |
| KDE Plasma 6 | Работает |
| GNOME | **Не поддерживается** — GNOME не даёт положить окно под иконки. Используйте видео-экспорт |

### Автозапуск (systemd)

```ini
# ~/.config/systemd/user/wallgen-live.service
[Unit]
Description=wallgen live wallpaper
After=graphical-session.target

[Service]
Type=simple
ExecStart=%h/.local/bin/wallgen-live --recipe %h/.config/wallgen/live.toml
Restart=on-failure

[Install]
WantedBy=graphical-session.target
```

```bash
systemctl --user daemon-reload
systemctl --user enable --now wallgen-live
```

## Windows

Окно создаётся без рамки и встраивается в `WorkerW` — служебное окно
рабочего стола, на котором лежат иконки. Так обои оказываются **за иконками**.

- Windows 10/11, стандартный Explorer;
- если Explorer перезапустится, хост заметит это (проверка раз в 5 секунд)
  и переустановит окно;
- `Win+D` показывает рабочий стол вместе с обоями.

```bat
wallgen-live.exe --recipe %APPDATA%\wallgen\live.toml
```

Автозапуск: `Win+R` → `shell:startup` → ярлык на `wallgen-live.exe`.

## Реакция на музыку

Источник — системный вывод, любой плеер:

| ОС | Механизм |
|---|---|
| Linux | `parec` (PipeWire/PulseAudio) или `pw-record`, monitor-источник |
| Windows | WASAPI loopback с устройства воспроизведения по умолчанию |

Нужен `pulseaudio-utils` (даёт `parec`) или `pipewire-tools`.
Если их нет, обои работают без реакции на звук — приложение сообщит об этом.

Микрофон не используется.

## Энергосбережение

Правила из секции `[power]` рецепта:

```toml
[power]
fps_active = 60
fps_powersave = 30
fps_min = 10
fps_max = 120
adaptive_resolution = true

[[power.rules]]
when = "screen_off"      # экран выключен
action = "pause"

[[power.rules]]
when = "fullscreen_app"  # другое приложение на весь экран
action = "pause"

[[power.rules]]
when = "on_battery"      # ноутбук на батарее
action = "throttle"      # → fps_powersave

[[power.rules]]
when = "silence"         # нет звука N секунд
secs = 20
action = "throttle"

[[power.rules]]
when = "screen_off"
action = "set_fps(5)"    # или любая частота 1..240
```

Доступные условия: `fullscreen_app`, `on_battery`, `screen_off`, `locked`,
`hidden`, `idle`, `silence`, `occluded`.

Действия: `pause`, `throttle`, `set_fps(N)`, `reduce_resolution`.

Всё это можно менять в GUI на вкладке «Энергосбережение» — без правки TOML.

## Отладка

```bash
# сохранить один кадр и выйти (без окна)
wallgen-live --recipe r.toml --output frame.png

# жёстко задать FPS
wallgen-live --fps 24

# список аудио-устройств
wallgen info
```

## Ограничения

- GNOME Wayland — живые обои невозможны (ограничение оболочки).
- При смене рабочего стола в некоторых DE возможна короткая тёмная вспышка.
- `WorkerW` в Windows иногда отсутствует в нестандартных сборках ОС — тогда
  программа сообщит об этом.
