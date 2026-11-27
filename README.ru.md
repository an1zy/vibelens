<div align="center">

# ● vibe.lens
### *Граф влияния (Blast Radius), порядок ревью PR и статический аудит для Git Diff*

[![CI](https://github.com/an1zy/vibelens/actions/workflows/ci.yml/badge.svg?style=for-the-badge)](https://github.com/an1zy/vibelens/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-pure_rust-18181b.svg?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Binary Size](https://img.shields.io/badge/binary-~2.8_MB-18181b.svg?style=for-the-badge)](https://github.com/an1zy/vibelens/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-18181b.svg?style=for-the-badge)](LICENSE)

[English](README.md) · **Русский**

<br/>

<img src="assets/demo.gif" alt="vibelens blast-radius HUD" width="880" />

</div>

---

Автономная Rust-утилита (~2.8 МБ бинарник, без C-зависимостей и внешних API). Параллельно индексирует репозиторий, привязывает куски `git diff` к конкретным функциям, типам, роутам и тестам, строит граф влияния до 3 уровней вглубь и ловит типичные косяки автогенерации до мержа.

## Как устроено

- **Разбор диффа (`git.rs`)**: читает незакоммиченные правки, `--staged`, неотслеживаемые файлы или любой диапазон (`main..HEAD`, `HEAD~1..HEAD`). Если рабочее дерево чистое — сам берёт дифф ветки относительно `main`/`master`.
- **Полиглотный индекс (`lang.rs`)**: параллельный обход с учётом `.gitignore` (`ignore` + `rayon`). Вытаскивает объявления символов, границы строк и исходящие ссылки для **Rust, TypeScript/JavaScript, Python, Go, C#, Java и C/C++**.
- **Граф влияния на 3 шага (`graph.rs`)**: маппит hunk'и диффа на задетые символы, прогоняет обратный BFS до глубины 3 (кто вызывает изменённую функцию -> какие роуты и тесты задеты) и сортирует файлы по реальному blast-score для приоритетного ревью.
- **Статический аудит (`slop.rs`)**: ищет в добавленных строках проглоченные исключения (`except: pass`, `catch {}`, игнор `Result`), заглушки (`todo!()`, `unimplemented!()`, `NotImplementedError`, `TODO: implement`), ослабленные или пустые тесты, опасные обходы (`verify=False`, `shell=True`, `eval(`, `unsafe`), копипастные блоки по 4 строки, `.unwrap()` в прод-коде на Rust и захардкоженные ключи.
- **Режимы вывода**:
  - Отчёт в терминал (`render_cli.rs`)
  - Автономный матовый HTML-дашборд с интерактивным графом и diff-вьюером (`--open` / `--html`)
  - Терминальный UI на `ratatui` (`--tui`)
  - Монохромная SVG-карточка (`--svg`) и Markdown-таблица для PR (`--md`)
  - JSON (`--json`) и порог для CI (`--fail-above <SCORE>`)

<div align="center">
<img src="assets/preview.svg" alt="vibelens SVG-карточка" width="840" />
</div>

## Использование

```bash
# Установка из исходников
cargo install --path .

# Анализ текущих правок или ветки относительно main
vibelens

# Открыть интерактивный HTML-граф в браузере
vibelens main..HEAD --open

# Запустить терминальный TUI
vibelens --tui

# Сгенерировать SVG-карточку и Markdown-блок для PR
vibelens main..HEAD --svg card.svg --md

# Упасть в CI с кодом 2, если slop_score выше порога
vibelens origin/main..HEAD --fail-above 45
```

## Сборка из исходников

Нужен только Rust (`stable`). Работает на Windows, Linux и macOS.

```bash
git clone https://github.com/an1zy/vibelens.git
cd vibelens
cargo test
cargo build --release
```
