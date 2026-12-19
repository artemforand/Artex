//! Слой платформы: ввод, вывод кадра и «системные» диалоги (текст, код, выбор картинки).
use crate::core::types::Orientation;

pub mod android;
pub mod headless;

#[derive(Clone, Copy, Debug)]
pub enum Ev {
    Down(f32, f32),
    Move(f32, f32),
    Up(f32, f32),
    /// Мультитач: (pointer_id, action: 0=down 2=move 1=up, x, y)
    Touch(i32, u8, f32, f32),
}

/// Запрос к системе. Ответ приходит через `poll_result`.
#[derive(Clone, Debug)]
pub enum Request {
    /// Однострочный ввод. `live` — показывать значение `{переменных}` под полем.
    Text {
        title: String,
        value: String,
        live: bool,
    },
    /// Системная клавиатура для поля инспектора. `mode`: "num" | "text" | "close";
    /// `bottom` — низ поля в долях высоты кадра. Ответы: ('L', текст) и ('D', "").
    Inline {
        mode: &'static str,
        value: String,
        bottom: f32,
    },
    /// Полноэкранный редактор кода. `lang`: "lua" (с подсветкой и проверкой) или "txt".
    Code {
        title: String,
        value: String,
        lang: String,
        vars: Vec<String>,
    },
    /// Выбор картинки из памяти телефона; `dir` — папка проекта.
    Pick {
        dir: String,
        images_dir: String,
    },
    /// Воспроизвести звук (путь к файлу).
    Sound {
        path: String,
    },
    /// Управление фоновой музыкой: cmd = "play" | "stop" | "volume".
    Music {
        cmd: String,
        arg: String,
        volume: f32,
    },
    /// Собрать standalone APK из текущего проекта.
    ExportApk {
        dir: String,
        name: String,
        pkg: String,
        version: String,
        icon: String,
    },
    Http {
        id: u32,
        method: String,
        content_type: String,
        url: String,
        body: String,
    },
    OpenUrl {
        url: String,
    },
    Python {
        action: String,
        arg: String,
        dir: String,
    },
}

pub trait Platform {
    fn size(&mut self) -> (i32, i32);
    fn poll(&mut self) -> Option<Ev>;
    fn present(&mut self, px: &[u32], w: i32, h: i32);
    fn request(&mut self, r: Request);
    /// ('T', текст) | ('I', имя картинки) | ('B', "") — кнопка «Назад».
    fn poll_result(&mut self) -> Option<(char, String)>;
    /// `back` — приложение само обработает «Назад» (иначе система закроет его).
    fn set_state(&mut self, orientation: Orientation, back: bool);
    fn now(&self) -> f64;
    /// Какую частоту кадров просит проект: 0 — как у устройства, 30/60/90/120, -1 — максимум экрана.
    /// Платформа может переключить режим дисплея (Android) — программный потолок кадров ставит `run`.
    fn set_fps(&mut self, _code: i32) {}
    fn sleep_frame(&mut self);
    /// Кадр пропущен (ничего не менялось). Headless использует это для своего счётчика кадров.
    /// Подождать `secs` секунд (потолок FPS). Headless ничего не ждёт.
    fn pace(&mut self, secs: f64) {
        if secs > 0.0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(secs));
        }
    }
    fn skipped(&mut self) {
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    fn running(&self) -> bool {
        true
    }
}

/// Ограничитель частоты кадров: считает, сколько ждать после кадра, чтобы держать ровно `cap` кадров в секунду.
/// Расписание копится (без дрейфа), а после долгого кадра не пытается «догнать» пачкой кадров.
#[derive(Default, Debug)]
pub struct Pacer {
    next: f64,
}

impl Pacer {
    /// `now` — текущее время (сек), `cap` — потолок кадров/с (`None` — без ограничения).
    /// Возвращает, сколько секунд подождать перед следующим кадром.
    pub fn wait(&mut self, now: f64, cap: Option<f64>) -> f64 {
        let Some(cap) = cap.filter(|c| *c > 0.0) else {
            self.next = now;
            return 0.0;
        };
        let period = 1.0 / cap;
        // отстали больше чем на кадр — начинаем расписание заново
        if self.next < now - period {
            self.next = now - period;
        }
        self.next += period;
        (self.next - now).max(0.0)
    }
}

#[cfg(test)]
mod pacer_tests {
    use super::Pacer;

    #[test]
    fn holds_cap_without_drift() {
        let mut p = Pacer::default();
        let (mut t, mut frames) = (0.0f64, 0u32);
        // кадр считается 5 мс, потолок 30 к/с → за 10 с ровно ~300 кадров
        while t < 10.0 {
            t += 0.005;
            t += p.wait(t, Some(30.0));
            frames += 1;
        }
        assert!((299..=301).contains(&frames), "{frames}");
    }

    #[test]
    fn slow_frames_are_not_delayed_and_no_burst_after_stall() {
        let mut p = Pacer::default();
        assert_eq!(p.wait(0.0, Some(60.0)).round() as i32, 0);
        // кадр занял 50 мс (дольше периода) → ждать не нужно
        assert_eq!(p.wait(0.05, Some(60.0)), 0.0);
        // сразу после зависания следующий кадр не обязан «догонять»: ждём не больше одного периода
        assert!(p.wait(0.05, Some(60.0)) <= 1.0 / 60.0 + 1e-9);
    }

    #[test]
    fn no_cap_never_waits() {
        let mut p = Pacer::default();
        assert_eq!(p.wait(1.0, None), 0.0);
    }
}
