# Живые обои на Linux и Windows

`wallgen live` рисует те же обои, что и редактор, прямо на рабочем столе.

```bash
wallgen live                    # запустить в фоне и вернуть управление
wallgen live --foreground       # работать в текущем терминале
wallgen live --status           # запущены ли, какой рецепт
wallgen live --stop             # остановить
wallgen live --recipe r.toml    # свой рецепт
wallgen live --fps 24           # жёстко задать частоту кадров
```

Настройки берутся из `<конфиг>/live.toml`:

| ОС | Путь |
|---|---|
| Linux | `~/.config/wallgen/live.toml` |
| Windows | `%APPDATA%\wallgen\live.toml` |

Кнопка «Сохранить рецепт» во вкладке «Живые обои» кладёт файл туда же.
Изменения подхватываются **на лету**: файл проверяется раз в 2 секунды,
обои перезагружают рецепт без перезапуска.

Фоновый процесс пишет `live.pid` и `live.log` рядом с рецептом.

## Linux

### Выбор хоста

| Сессия | Механизм | Статус |
|---|---|---|
| X11 | `_NET_WM_WINDOW_TYPE_DESKTOP` + `BELOW` | KDE, Xfce, MATE, Cinnamon, i3 |
| Wayland + wlr-layer-shell | слой `background` | KDE Plasma, Sway, Hyprland, river, labwc, Wayfire |
| GNOME Wayland | — | **не поддерживается** (Mutter не даёт layer-shell) |
| GNOME X11 | окно рабочего стола | работает |

На Wayland программа сама проверяет наличие `zwlr_layer_shell_v1` и выбирает
подходящий хост. Если layer-shell нет, печатается понятное сообщение:
GNOME не умеет живые обои, нужна X11-сессия или KDE/Sway.

### Автозапуск

```bash
wallgen autostart enable     # включить
wallgen autostart status     # проверить
wallgen autostart disable    # выключить
```

Если systemd пользователя работает, создаётся unit
`~/.config/systemd/user/wallgen-live.service`:

```ini
[Unit]
Description=wallgen live wallpaper
After=graphical-session.target

[Service]
ExecStart="/path/to/wallgen" live --foreground
Restart=on-failure
RestartSec=3

[Install]
WantedBy=graphical-session.target
```

Иначе используется XDG-автозапуск:
`~/.config/autostart/wallgen-live.desktop`.

То же самое можно включить галочкой в редакторе, вкладка «Живые обои».

## Windows

Окно создаётся без рамки и встраивается в `WorkerW` — служебное окно
рабочего стола, на котором лежат иконки. Так обои оказываются **за иконками**.

- Windows 10/11, стандартный Explorer;
- учитывается масштабирование 125–150% (per-monitor DPI aware);
- окно не активируется и не попадает в Alt+Tab;
- если Explorer перезапустится, хост заметит это (проверка раз в 5 секунд)
  и переустановит окно;
- `Win+D` показывает рабочий стол вместе с обоями.

```bat
wallgen.exe live
wallgen.exe live --stop
wallgen.exe autostart enable
```

Автозапуск пишется в реестр:
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\WallGenLive`.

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
action = { set_fps = 5 } # или любая частота 1..240
```

Доступные условия: `fullscreen_app`, `on_battery`, `screen_off`, `locked`,
`hidden`, `idle`, `silence`, `occluded`.

Действия: `pause`, `throttle`, `{ set_fps = N }`, `reduce_resolution`.

Всё это можно менять в GUI на вкладке «Энергосбережение» — без правки TOML.

## Отладка

```bash
# сохранить один кадр и выйти (без окна)
wallgen live --recipe r.toml --output frame.png

# лог фонового процесса
tail -f ~/.config/wallgen/live.log

# список аудио-устройств
wallgen info
```

## Ограничения

- GNOME Wayland — живые обои невозможны (Mutter не реализует layer-shell).
- При смене рабочего стола в некоторых DE возможна короткая тёмная вспышка.
- `WorkerW` в Windows иногда отсутствует в нестандартных сборках ОС — тогда
  программа сообщит об этом.
