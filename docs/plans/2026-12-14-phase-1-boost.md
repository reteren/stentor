# Boost Prototype Implementation Plan

> **Для агента:** выполнять по задачам через `superpowers:executing-plans`, в этой же сессии. Субагенты только по просьбе автора. Отмечать шаги `- [ ]`.

**Goal:** из командной строки усилить любую звучащую программу до 200 % и узнать реальную задержку.

**Architecture:** `stentor-core` считает громкость и ограничивает пики. `stentor-audio` находит сессию, сохраняет её громкость, приглушает, перехватывает, усиливает и выводит копию в то же устройство.

**Tech Stack:** Rust, `wasapi` 0.28 (потоки), `windows` 0.62 (сессии и громкость), `thiserror`, `serde`.

**Spec:** `docs/REQUIREMENTS.md` (R1, R8), `docs/ARCHITECTURE.md`, `docs/DECISIONS.md` (D-002…D-006).

## Global Constraints

- Громкость программы: 0.0…2.0. Громкость сессии при усилении: 0.001. Потолок лимитера: 0.98.
- Формат цепочки: 48 кГц, стерео, f32.
- Без драйверов, внедрения, сети.
- Громкость чужой программы меняется только после записи в файл восстановления.
- В аудиопотоке нет блокировок, выделений памяти, логов и файлов.

## Review Focus

1. Вылет во время усиления: громкость должна вернуться при следующем запуске (задача 3).
2. Усиливаемая программа закрылась: поток завершается сам, без зависания (задача 4).
3. Программа была на Mute или на своей громкости 30 %: возвращается именно это состояние (задачи 3, 4).
4. NaN или бесконечность в звуке: в выход не попадает (задача 1).
5. Родитель и потомок звучат одновременно: звук не удваивается (задача 2).
6. В перехват попал неприглушённый звук (старт, системный микшер, новая сессия): он усилился бы в 2000 раз и ударил по ушам. Вместо него тишина (задачи 1, 4).
7. У программы несколько сессий, часть появилась уже во время усиления: приглушаются и запоминаются все (задача 4).

---

### Task 1: Громкость и лимитер

**Files:** Create `crates/stentor-core/src/gain.rs`, `crates/stentor-core/src/limiter.rs`, `crates/stentor-core/src/leak_guard.rs`. Modify `crates/stentor-core/src/lib.rs`. Тесты в этих же файлах.

**Interfaces, Produces:**

```rust
pub const MAX_VOLUME: f32 = 2.0;
pub const BOOST_SESSION_VOLUME: f32 = 0.001;
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumePlan { pub session_volume: f32, pub boost_gain: Option<f32> }
/// `user` 0..=2, `duck` 0..=1; вне диапазона обрезать, не число заменить на 1.0.
pub fn plan_volume(user: f32, duck: f32) -> VolumePlan;

pub struct Limiter { /* private */ }
impl Limiter {
    pub fn new(sample_rate: u32, ceiling: f32) -> Self;
    /// Чередующееся стерео, общее усиление для обоих каналов.
    pub fn process(&mut self, samples: &mut [f32]);
}

/// Стоит до усиления. Приглушённый звук не бывает громче `session_volume`, поэтому блок
/// с пиком выше `2 * session_volume` приглушить забыли: он и следующие 50 мс становятся тишиной.
pub struct LeakGuard { /* private */ }
impl LeakGuard {
    pub fn new(sample_rate: u32, session_volume: f32) -> Self;
    /// Чередующееся стерео. `true`, если блок заглушён.
    pub fn process(&mut self, samples: &mut [f32]) -> bool;
}
```

- [ ] **Step 1: Тесты `plan_volume`**

```rust
assert_eq!(plan_volume(0.5, 1.0), VolumePlan { session_volume: 0.5, boost_gain: None });
assert_eq!(plan_volume(1.0, 1.0).boost_gain, None);
let p = plan_volume(2.0, 1.0);
assert_eq!(p.session_volume, BOOST_SESSION_VOLUME);
assert!((p.boost_gain.unwrap() - 2000.0).abs() < 0.1);
assert_eq!(plan_volume(2.0, 0.25), VolumePlan { session_volume: 0.5, boost_gain: None });
assert_eq!(plan_volume(9.0, 1.0), plan_volume(2.0, 1.0));
assert_eq!(plan_volume(f32::NAN, 1.0), plan_volume(1.0, 1.0));
```

- [ ] **Step 2: Тесты лимитера** (48000, 0.98)
  - `quiet_is_untouched`: синус с пиком 0.5 выходит без изменений.
  - `never_exceeds_ceiling`: синус с пиком 2.0, каждый отсчёт `abs() <= 0.98 + 1e-6`.
  - `recovers`: после громкого куска и 1 секунды пика 0.5 последний пик больше 0.495.
  - `keeps_stereo_ratio`: вход L=2.0, R=1.0, на выходе R/L = 0.5.
  - `bad_samples_become_silence`: NaN и бесконечность дают 0.0, следующие кадры нормальные.
- [ ] **Step 2а: Тесты `LeakGuard`** (48000, 0.001)
  - `attenuated_audio_passes`: блок с пиком 0.001 не меняется.
  - `full_volume_block_is_silenced`: один отсчёт 0.5 в конце блока обнуляет весь блок.
  - `stays_silent_for_50_ms_then_reopens`: после срабатывания 2400 кадров тишины, затем звук проходит.
  - `non_finite_samples_are_a_leak`: NaN обнуляет блок.
- [ ] **Step 3:** `cargo test -p stentor-core`. Ожидание: не компилируется.
- [ ] **Step 4: Реализация.** Лимитер без заглядывания вперёд, чтобы не добавлять задержку. На каждый кадр:

```text
target = min(1, ceiling / peak)
gain   = target, если target < gain, иначе gain + (target - gain) * release
release = 1 - exp(-1 / (0.1 * sample_rate))   // 100 мс
```

- [ ] **Step 5:** `cargo test -p stentor-core`. Ожидание: PASS.
- [ ] **Step 6:** commit `feat: add volume planning and limiter`

### Task 2: Список сессий

**Files:** Create `crates/stentor-audio/src/error.rs`, `src/sessions.rs`, `src/process_tree.rs`, `examples/sessions.rs`. Modify `src/lib.rs`, `Cargo.toml`.

**Interfaces, Produces:**

```rust
#[derive(Debug, thiserror::Error)]
pub enum AudioError { Windows(windows::core::Error), Wasapi(wasapi::WasapiError), SessionNotFound(u32), Io(std::io::Error) }

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub pid: u32, pub exe: PathBuf, pub device_id: String, pub instance_id: String,
    pub volume: f32, pub muted: bool, pub active: bool,
}
/// Сессии одного устройства; None означает системное по умолчанию. Без системных звуков и своей сессии.
pub fn list_sessions(device_id: Option<&str>) -> Result<Vec<SessionInfo>, AudioError>;
pub fn set_session_state(device_id: &str, instance_id: &str, volume: f32, muted: bool) -> Result<(), AudioError>;
/// Убирает pid, чей предок тоже в списке.
pub fn capture_roots(pids: &[u32], parent_of: &HashMap<u32, u32>) -> Vec<u32>;
/// `pid` равен `root` или его потомок.
pub fn in_tree(pid: u32, root: u32, parent_of: &HashMap<u32, u32>) -> bool;
/// Ребёнок -> родитель. Связь отбрасывается, если «родитель» создан позже ребёнка (pid занят заново).
pub fn parent_map() -> Result<HashMap<u32, u32>, AudioError>;
```

- [ ] **Step 1: Тесты `capture_roots`:** `[10, 20]`, где 20 потомок 10, дают `[10]`; внук через промежуточный процесс тоже убирается; независимые остаются; цикл в `parent_of` не зависает.
- [ ] **Step 2:** `cargo test -p stentor-audio`. Ожидание: не компилируется.
- [ ] **Step 3: Реализация.** `IAudioSessionManager2`, `IAudioSessionControl2`, `ISimpleAudioVolume`. Путь к exe через `QueryFullProcessImageNameW`, родители через `CreateToolhelp32Snapshot`. Нет доступа к процессу: пропустить сессию, а не весь список. Проверить точное имя типа ошибки в `wasapi`.
- [ ] **Step 4:** пример `sessions` печатает pid, exe, громкость, Mute. Включить музыку, выполнить `cargo run -p stentor-audio --example sessions`, сравнить с микшером Windows.
- [ ] **Step 5:** commit `feat: list audio sessions`

### Task 3: Восстановление громкости

**Files:** Create `crates/stentor-audio/src/recovery.rs`.

**Interfaces, Consumes:** `set_session_state`. **Produces:**

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecoveryEntry { pub exe: PathBuf, pub device_id: String, pub instance_id: String, pub volume: f32, pub muted: bool }
pub struct Recovery { /* path + entries */ }
impl Recovery {
    pub fn open(path: &Path) -> Result<Self, AudioError>;   // нет файла: пусто; битый: переименовать в .bad
    pub fn entries(&self) -> &[RecoveryEntry];
    pub fn remember(&mut self, e: RecoveryEntry) -> Result<(), AudioError>;
    pub fn forget(&mut self, instance_id: &str) -> Result<(), AudioError>;
    /// Возвращает громкости. Запись удаляется только после успеха.
    pub fn restore_with(&mut self, apply: impl FnMut(&RecoveryEntry) -> Result<(), AudioError>) -> Result<(), AudioError>;
}
```

- [ ] **Step 1: Тесты** (во временной папке): запись переживает повторное открытие вместе с `muted: true` и `volume: 0.3`; повторный `remember` того же `instance_id` **не** заменяет исходную громкость; при ошибке `apply` запись остаётся; битый файл даёт пустой список и файл `.bad`.
- [ ] **Step 2:** `cargo test -p stentor-audio recovery`. Ожидание: не компилируется.
- [ ] **Step 3: Реализация.** Запись через временный файл и `rename`.
- [ ] **Step 4:** тесты PASS.
- [ ] **Step 5: Проверить `instance_id`** после перезапуска программы. Если он меняется, для закрытой программы запись не найдёт сессию: тогда искать по `exe` + `device_id`. Результат записать в `docs/RESEARCH.md`.
- [ ] **Step 6:** commit `feat: remember volumes for crash recovery`

### Task 4: Цепочка усиления

**Files:** Create `crates/stentor-audio/src/boost.rs`, `crates/stentor-audio/examples/boost.rs`.

**Interfaces, Consumes:** `VolumePlan`, `Limiter`, `SessionInfo`, `set_session_state`, `Recovery`. **Produces:**

```rust
pub struct BoostStats { pub underruns: u64, pub leaks: u64, pub queued_frames: u32, pub running: bool }
pub enum Supervision { Running, SourceGone, ChangedOutside }
pub struct BoostStream { /* поток + атомики */ }
impl BoostStream {
    /// Приглушает все сессии дерева `root_pid` на устройстве, а не одну.
    pub fn start(device_id: &str, root_pid: u32, boost_gain: f32, recovery: &mut Recovery) -> Result<Self, AudioError>;
    /// Вызывать примерно раз в 100 мс: приглушает новые сессии дерева, замечает чужое изменение громкости.
    pub fn supervise(&mut self, recovery: &mut Recovery) -> Result<Supervision, AudioError>;
    pub fn set_gain(&self, boost_gain: f32);
    pub fn stats(&self) -> BoostStats;
    pub fn stop(self, recovery: &mut Recovery) -> Result<(), AudioError>;
}
```

- [ ] **Step 1: Порядок запуска.** Открыть перехват и вывод на `device_id`, затем `remember` для каждой сессии дерева, затем громкость всех сессий 0.001, затем старт. Любая ошибка: вернуть исходное состояние. Программа была на Mute: не запускать вывод, вернуть ошибку.
- [ ] **Step 2: Поток.** События WASAPI, поток MMCSS `Pro Audio`, заранее выделенный буфер с запасом ёмкости (`read_from_device_to_deque` иначе выделяет память). Порядок: `LeakGuard`, усиление, `Limiter`. Цель в очереди 10 мс, больше 40 мс лишнее отбросить. Усиление менять плавно за 10 мс.
- [ ] **Step 2а: Надзор.** Новая сессия дерева: `remember`, затем 0.001. Windows может открыть её сразу с запомненной громкостью 0.001, тогда исходной считать громкость соседней сессии той же программы. Чужое изменение громкости: усиление снять, новое значение этой сессии оставить, остальные вернуть.
- [ ] **Step 3: Остановка.** `stop` и конец процесса-источника. После закрытия источника поток завершается за 1 секунду, `running` становится `false`.
- [ ] **Step 4: Пример.** `cargo run --release -p stentor-audio --example boost -- <pid> <percent>`. При старте вернуть громкости из файла, Enter останавливает, раз в секунду печатать `BoostStats`.
- [ ] **Step 5: Проверить руками:** 100 → 200 % слышно громче и без хрипа; Enter возвращает прежнюю громкость; закрытие программы завершает пример; `taskkill /F` во время усиления и новый запуск возвращают громкость.
- [ ] **Step 6:** commit `feat: boost an app above 100 percent`

### Task 5: Замер задержки

**Files:** Create `crates/stentor-audio/examples/latency.rs`.

- [ ] **Step 1:** дочерний процесс раз в секунду играет щелчок с пиком 0.1. Его усиливаем до 200 %. Отдельно пишем loopback всего устройства: там виден тихий оригинал (около 0.0001) и затем копия (около 0.2). Разница между ними и есть добавленная задержка, часы сверять не нужно. Остальные программы на время замера закрыть.
- [ ] **Step 2:** напечатать минимум, медиану и 95-й перцентиль по 60 щелчкам, число `underruns`.
- [ ] **Step 3:** записать результаты в `docs/RESEARCH.md`: проводные наушники и Bluetooth.
- [ ] **Step 4:** commit `test: measure added boost latency`

### Task 6: Настоящие программы и решение

- [ ] **Step 1:** по 10 минут на 200 %: игра, Discord, браузер, Spotify. Проверить щелчки, двойной звук, рассинхрон с видео, нагрузку на процессор.
- [ ] **Step 2:** коротко: Teams, игра с античитом, программа от администратора, монопольный режим, устройство не на 48 кГц, смена устройства на ходу. Игру с античитом запускает автор.
- [ ] **Step 3:** записать таблицу в `docs/RESEARCH.md`, подтвердить или изменить D-004 и D-005.
- [ ] **Step 4:** сверить с «Готово, когда» фазы 1 в `ROADMAP.md`. Не выполнено: остановиться и обсудить с автором.
- [ ] **Step 5:** commit `docs: record boost prototype results`
