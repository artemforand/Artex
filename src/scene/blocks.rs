//! Визуальные блоки (как в Pocket Code): хранение, метаданные и компиляция в быстрый Lua.
use super::model::quote;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockCat {
    Event,
    Control,
    Look,
    Data,
    Net,
    Lua,
    /// «Чистые» узлы данных (без exec-пинов): переменная, математика, сравнение…
    Pure,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlockKind {
    LoadRes,
    #[default]
    OnStart,
    OnProcess,
    OnTap,
    OnPress,
    OnRelease,
    OnTouchMove,
    OnVarChanged,
    OnPropChanged,
    OnSignal,
    Wait,
    Repeat,
    Forever,
    If,
    IfFloor,
    Else,
    End,
    SetPos,
    MoveBy,
    SetSize,
    SetText,
    SetFontSize,
    SetColor,
    SetVisible,
    SetRadius,
    SetStroke,
    SetShadow,
    SetVar,
    AddVar,
    MoveSlide,
    SetCamera,
    CreateElem,
    CloneElem,
    Spawn,
    Destroy,
    SetFlip,
    SetBar,
    SetTexture,
    SetProp,
    GetProp,
    Intercept,
    ExportVar,
    Bind,
    Emit,
    PlaySound,
    PlayMusic,
    StopMusic,
    CameraShake,
    Particles,
    CustomParticles,
    GoNode,
    RunLua,
    Branch,
    Sequence,
    DVar,
    DProp,
    DMath,
    DCompare,
    DLogic,
    DNot,
    DRand,
    DLit,
    DConcat,
    Log,
    DoOnce,
    FlipFlop,
    While,
    RandomSwitch,
    DAbs,
    DMin,
    DMax,
    DClamp,
    HttpGet,
    HttpPost,
    OpenUrl,
    DHttpResp,
    DHttpStatus,
    LuaCall,
    LuaSetGlobal,
    DLuaExpr,
}

/// Узел Blueprint-графа. Поля `target/a/b/c` — значения «пинов» узла (см. [`fields`]).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Block {
    pub kind: BlockKind,
    pub target: String,
    pub a: String,
    pub b: String,
    pub c: String,
    /// Уникальный номер узла в графе (0 — старый плоский список, см. [`migrate`]).
    pub id: u32,
    /// Положение узла на холсте (единицы интерфейса, без масштаба).
    pub x: f32,
    pub y: f32,
    /// Куда ведут exec-выходы (id узла, 0 — никуда). См. [`exec_outs`].
    pub out: [u32; 3],
    /// Дополнительные exec-выходы (слоты 3, 4, ...) для разветвителя сигнала.
    pub extra_outs: Vec<u32>,
    /// Какой узел данных подключён к полям a, b, c (0 — поле не подключено).
    pub ins: [u32; 3],
}

impl Block {
    pub fn out_count(&self) -> usize {
        if self.kind == BlockKind::Sequence {
            3 + self.extra_outs.len()
        } else {
            exec_outs(self.kind).len()
        }
    }
    pub fn get_out(&self, slot: usize) -> u32 {
        if slot < 3 {
            self.out[slot]
        } else {
            self.extra_outs.get(slot - 3).copied().unwrap_or(0)
        }
    }
    pub fn set_out(&mut self, slot: usize, target: u32) {
        if slot < 3 {
            self.out[slot] = target;
        } else {
            let idx = slot - 3;
            if idx >= self.extra_outs.len() {
                self.extra_outs.resize(idx + 1, 0);
            }
            self.extra_outs[idx] = target;
        }
    }
    pub fn any_out_is(&self, target: u32) -> bool {
        self.out.contains(&target) || self.extra_outs.contains(&target)
    }
    pub fn find_out(&self, target: u32) -> Option<usize> {
        if let Some(i) = self.out.iter().position(|&v| v == target) {
            Some(i)
        } else {
            self.extra_outs
                .iter()
                .position(|&v| v == target)
                .map(|i| i + 3)
        }
    }
    pub fn add_seq_out(&mut self) {
        if self.kind == BlockKind::Sequence {
            self.extra_outs.push(0);
        }
    }
    pub fn remove_seq_out(&mut self) {
        if self.kind == BlockKind::Sequence && !self.extra_outs.is_empty() {
            self.extra_outs.pop();
        }
    }
}

impl BlockKind {
    pub fn name(self) -> &'static str {
        match self {
            BlockKind::OnStart => "OnStart",
            BlockKind::OnProcess => "OnProcess",
            BlockKind::OnTap => "OnTap",
            BlockKind::OnRelease => "OnRelease",
            BlockKind::OnPress => "OnPress",
            BlockKind::OnTouchMove => "OnTouchMove",
            BlockKind::OnVarChanged => "OnVarChanged",
            BlockKind::OnPropChanged => "OnPropChanged",
            BlockKind::OnSignal => "OnSignal",
            BlockKind::LoadRes => "LoadRes",
            BlockKind::Wait => "Wait",
            BlockKind::Repeat => "Repeat",
            BlockKind::Forever => "Forever",
            BlockKind::If => "If",
            BlockKind::IfFloor => "IfFloor",
            BlockKind::Else => "Else",
            BlockKind::End => "End",
            BlockKind::SetPos => "SetPos",
            BlockKind::MoveBy => "MoveBy",
            BlockKind::SetSize => "SetSize",
            BlockKind::SetText => "SetText",
            BlockKind::SetFontSize => "SetFontSize",
            BlockKind::SetColor => "SetColor",
            BlockKind::SetVisible => "SetVisible",
            BlockKind::SetRadius => "SetRadius",
            BlockKind::SetStroke => "SetStroke",
            BlockKind::SetShadow => "SetShadow",
            BlockKind::SetVar => "SetVar",
            BlockKind::AddVar => "AddVar",
            BlockKind::MoveSlide => "MoveSlide",
            BlockKind::SetCamera => "SetCamera",
            BlockKind::CreateElem => "CreateElem",
            BlockKind::CloneElem => "CloneElem",
            BlockKind::Spawn => "Spawn",
            BlockKind::Destroy => "Destroy",
            BlockKind::SetFlip => "SetFlip",
            BlockKind::SetBar => "SetBar",
            BlockKind::SetTexture => "SetTexture",
            BlockKind::SetProp => "SetProp",
            BlockKind::GetProp => "GetProp",
            BlockKind::Intercept => "Intercept",
            BlockKind::ExportVar => "ExportVar",
            BlockKind::Bind => "Bind",
            BlockKind::Emit => "Emit",
            BlockKind::PlaySound => "PlaySound",
            BlockKind::PlayMusic => "PlayMusic",
            BlockKind::StopMusic => "StopMusic",
            BlockKind::CameraShake => "CameraShake",
            BlockKind::Particles => "Particles",
            BlockKind::CustomParticles => "CustomParticles",
            BlockKind::GoNode => "GoNode",
            BlockKind::RunLua => "RunLua",
            BlockKind::Branch => "Branch",
            BlockKind::Sequence => "Sequence",
            BlockKind::DVar => "DVar",
            BlockKind::DProp => "DProp",
            BlockKind::DMath => "DMath",
            BlockKind::DCompare => "DCompare",
            BlockKind::DLogic => "DLogic",
            BlockKind::DNot => "DNot",
            BlockKind::DRand => "DRand",
            BlockKind::DLit => "DLit",
            BlockKind::DConcat => "DConcat",
            BlockKind::Log => "Log",
            BlockKind::DoOnce => "DoOnce",
            BlockKind::FlipFlop => "FlipFlop",
            BlockKind::While => "While",
            BlockKind::RandomSwitch => "RandomSwitch",
            BlockKind::DAbs => "DAbs",
            BlockKind::DMin => "DMin",
            BlockKind::DMax => "DMax",
            BlockKind::DClamp => "DClamp",
            BlockKind::HttpGet => "HttpGet",
            BlockKind::HttpPost => "HttpPost",
            BlockKind::OpenUrl => "OpenUrl",
            BlockKind::DHttpResp => "DHttpResp",
            BlockKind::DHttpStatus => "DHttpStatus",
            BlockKind::LuaCall => "LuaCall",
            BlockKind::LuaSetGlobal => "LuaSetGlobal",
            BlockKind::DLuaExpr => "DLuaExpr",
        }
    }

    pub fn parse(s: &str) -> Option<BlockKind> {
        Some(match s {
            "Log" => BlockKind::Log,
            "DoOnce" => BlockKind::DoOnce,
            "FlipFlop" => BlockKind::FlipFlop,
            "While" => BlockKind::While,
            "RandomSwitch" => BlockKind::RandomSwitch,
            "DAbs" => BlockKind::DAbs,
            "DMin" => BlockKind::DMin,
            "DMax" => BlockKind::DMax,
            "DClamp" => BlockKind::DClamp,
            "OnStart" => BlockKind::OnStart,
            "OnProcess" => BlockKind::OnProcess,
            "OnTap" => BlockKind::OnTap,
            "OnRelease" => BlockKind::OnRelease,
            "OnPress" => BlockKind::OnPress,
            "OnTouchMove" => BlockKind::OnTouchMove,
            "OnVarChanged" => BlockKind::OnVarChanged,
            "OnPropChanged" => BlockKind::OnPropChanged,
            "OnSignal" => BlockKind::OnSignal,
            "LoadRes" => BlockKind::LoadRes,
            "Wait" => BlockKind::Wait,
            "Repeat" => BlockKind::Repeat,
            "Forever" => BlockKind::Forever,
            "If" => BlockKind::If,
            "IfFloor" => BlockKind::IfFloor,
            "Else" => BlockKind::Else,
            "End" => BlockKind::End,
            "SetPos" => BlockKind::SetPos,
            "MoveBy" => BlockKind::MoveBy,
            "SetSize" => BlockKind::SetSize,
            "SetText" => BlockKind::SetText,
            "SetFontSize" => BlockKind::SetFontSize,
            "SetColor" => BlockKind::SetColor,
            "SetVisible" => BlockKind::SetVisible,
            "SetRadius" => BlockKind::SetRadius,
            "SetStroke" => BlockKind::SetStroke,
            "SetShadow" => BlockKind::SetShadow,
            "SetVar" => BlockKind::SetVar,
            "AddVar" => BlockKind::AddVar,
            "MoveSlide" => BlockKind::MoveSlide,
            "SetCamera" => BlockKind::SetCamera,
            "CreateElem" => BlockKind::CreateElem,
            "CloneElem" => BlockKind::CloneElem,
            "Spawn" => BlockKind::Spawn,
            "Destroy" => BlockKind::Destroy,
            "SetFlip" => BlockKind::SetFlip,
            "SetBar" => BlockKind::SetBar,
            "SetTexture" => BlockKind::SetTexture,
            "SetProp" => BlockKind::SetProp,
            "GetProp" => BlockKind::GetProp,
            "Intercept" => BlockKind::Intercept,
            "ExportVar" => BlockKind::ExportVar,
            "Bind" => BlockKind::Bind,
            "Emit" => BlockKind::Emit,
            "PlaySound" => BlockKind::PlaySound,
            "PlayMusic" => BlockKind::PlayMusic,
            "StopMusic" => BlockKind::StopMusic,
            "CameraShake" => BlockKind::CameraShake,
            "Particles" => BlockKind::Particles,
            "CustomParticles" => BlockKind::CustomParticles,
            "GoNode" => BlockKind::GoNode,
            "RunLua" => BlockKind::RunLua,
            "Branch" => BlockKind::Branch,
            "Sequence" => BlockKind::Sequence,
            "DVar" => BlockKind::DVar,
            "DProp" => BlockKind::DProp,
            "DMath" => BlockKind::DMath,
            "DCompare" => BlockKind::DCompare,
            "DLogic" => BlockKind::DLogic,
            "DNot" => BlockKind::DNot,
            "DRand" => BlockKind::DRand,
            "DLit" => BlockKind::DLit,
            "DConcat" => BlockKind::DConcat,
            "HttpGet" => BlockKind::HttpGet,
            "HttpPost" => BlockKind::HttpPost,
            "OpenUrl" => BlockKind::OpenUrl,
            "DHttpResp" => BlockKind::DHttpResp,
            "DHttpStatus" => BlockKind::DHttpStatus,
            "LuaCall" => BlockKind::LuaCall,
            "LuaSetGlobal" => BlockKind::LuaSetGlobal,
            "DLuaExpr" => BlockKind::DLuaExpr,
            _ => return None,
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            BlockKind::OnStart => "При старте",
            BlockKind::OnProcess => "Каждый кадр",
            BlockKind::OnTap => "При клике (тап)",
            BlockKind::OnPress => "При нажатии (палец вниз)",
            BlockKind::OnRelease => "При отпускании",
            BlockKind::OnTouchMove => "При движении по объекту",
            BlockKind::OnVarChanged => "Когда переменная меняется",
            BlockKind::OnPropChanged => "Когда свойство меняется",
            BlockKind::OnSignal => "Когда пришёл сигнал",
            BlockKind::LoadRes => "Загрузить картинки (% в переменную)",
            BlockKind::Wait => "Ждать (сек)",
            BlockKind::Repeat => "Повторить N раз",
            BlockKind::Forever => "Повторять всегда",
            BlockKind::If => "Если условие",
            BlockKind::IfFloor => "Если на полу",
            BlockKind::Else => "Иначе",
            BlockKind::End => "Конец блока",
            BlockKind::SetPos => "Позиция X, Y",
            BlockKind::MoveBy => "Сдвинуть dX, dY",
            BlockKind::SetSize => "Размер Ш, В",
            BlockKind::SetText => "Задать текст",
            BlockKind::SetFontSize => "Размер текста",
            BlockKind::SetColor => "Задать цвет",
            BlockKind::SetVisible => "Видимость",
            BlockKind::SetRadius => "Скругление углов",
            BlockKind::SetStroke => "Обводка текста",
            BlockKind::SetShadow => "Тень объекта",
            BlockKind::SetVar => "Задать переменную",
            BlockKind::AddVar => "Изменить переменную",
            BlockKind::MoveSlide => "Двигать со столкн.",
            BlockKind::SetCamera => "Камера следит за",
            BlockKind::CreateElem => "Создать элемент",
            BlockKind::CloneElem => "Клонировать объект",
            BlockKind::Spawn => "Создать копию",
            BlockKind::Destroy => "Удалить объект",
            BlockKind::SetFlip => "Отразить (Flip H)",
            BlockKind::SetBar => "Задать шкалу",
            BlockKind::SetTexture => "Сменить текстуру",
            BlockKind::SetProp => "Задать свойство",
            BlockKind::GetProp => "Переменная = свойство",
            BlockKind::Intercept => "Перехватить значение",
            BlockKind::ExportVar => "Экспорт (@export)",
            BlockKind::Bind => "Связать свойство с переменной",
            BlockKind::Emit => "Отправить сигнал",
            BlockKind::PlaySound => "Звук",
            BlockKind::PlayMusic => "Музыка",
            BlockKind::StopMusic => "Стоп музыка",
            BlockKind::CameraShake => "Тряска камеры",
            BlockKind::Particles => "Частицы",
            BlockKind::CustomParticles => "Кастомные частицы",
            BlockKind::GoNode => "Перейти на ноду",
            BlockKind::RunLua => "Выполнить Lua",
            BlockKind::Log => "Лог (Log)",
            BlockKind::DoOnce => "Один раз (Do Once)",
            BlockKind::FlipFlop => "Переключатель (FlipFlop)",
            BlockKind::While => "Пока (While)",
            BlockKind::RandomSwitch => "Случайный выход",
            BlockKind::DAbs => "Модуль (Abs)",
            BlockKind::DMin => "Минимум",
            BlockKind::DMax => "Максимум",
            BlockKind::DClamp => "Ограничить (Clamp)",
            BlockKind::Branch => "Ветвление (Branch)",
            BlockKind::Sequence => "Разделить сигнал (Sequence)",
            BlockKind::DVar => "Получить переменную",
            BlockKind::DProp => "Получить свойство",
            BlockKind::DMath => "Математика A ? B",
            BlockKind::DCompare => "Сравнить A ? B …",
            BlockKind::DLogic => "И / ИЛИ",
            BlockKind::DNot => "НЕ",
            BlockKind::DRand => "Случайное число",
            BlockKind::DLit => "Значение (константа)",
            BlockKind::DConcat => "Склеить текст",
            BlockKind::HttpGet => "HTTP GET запрос",
            BlockKind::HttpPost => "HTTP POST запрос",
            BlockKind::OpenUrl => "Открыть ссылку в браузере",
            BlockKind::DHttpResp => "HTTP ответ (текст)",
            BlockKind::DHttpStatus => "HTTP код статуса",
            BlockKind::LuaCall => "Вызвать функцию Lua",
            BlockKind::LuaSetGlobal => "Lua переменная = значение",
            BlockKind::DLuaExpr => "Lua выражение (значение)",
        }
    }

    pub fn cat(self) -> BlockCat {
        match self {
            BlockKind::OnStart
            | BlockKind::OnProcess
            | BlockKind::OnTap
            | BlockKind::OnPress
            | BlockKind::OnRelease
            | BlockKind::OnTouchMove
            | BlockKind::OnVarChanged
            | BlockKind::OnPropChanged
            | BlockKind::OnSignal => BlockCat::Event,
            BlockKind::Log
            | BlockKind::DoOnce
            | BlockKind::FlipFlop
            | BlockKind::While
            | BlockKind::RandomSwitch => BlockCat::Control,
            BlockKind::DAbs | BlockKind::DMin | BlockKind::DMax | BlockKind::DClamp => {
                BlockCat::Pure
            }
            BlockKind::LoadRes
            | BlockKind::Wait
            | BlockKind::Repeat
            | BlockKind::Forever
            | BlockKind::If
            | BlockKind::IfFloor
            | BlockKind::Else
            | BlockKind::End
            | BlockKind::Branch
            | BlockKind::Sequence => BlockCat::Control,
            BlockKind::DVar
            | BlockKind::DProp
            | BlockKind::DMath
            | BlockKind::DCompare
            | BlockKind::DLogic
            | BlockKind::DNot
            | BlockKind::DRand
            | BlockKind::DLit
            | BlockKind::DConcat
            | BlockKind::DHttpResp
            | BlockKind::DHttpStatus
            | BlockKind::DLuaExpr => BlockCat::Pure,
            BlockKind::SetPos
            | BlockKind::MoveBy
            | BlockKind::SetSize
            | BlockKind::SetText
            | BlockKind::SetFontSize
            | BlockKind::SetColor
            | BlockKind::SetVisible
            | BlockKind::SetRadius
            | BlockKind::SetStroke
            | BlockKind::SetShadow
            | BlockKind::MoveSlide
            | BlockKind::SetCamera
            | BlockKind::CreateElem
            | BlockKind::CloneElem
            | BlockKind::Spawn
            | BlockKind::Destroy
            | BlockKind::SetFlip
            | BlockKind::SetBar
            | BlockKind::SetTexture
            | BlockKind::SetProp => BlockCat::Look,
            BlockKind::SetVar
            | BlockKind::AddVar
            | BlockKind::GetProp
            | BlockKind::Intercept
            | BlockKind::ExportVar
            | BlockKind::Bind
            | BlockKind::Emit
            | BlockKind::GoNode
            | BlockKind::PlaySound
            | BlockKind::PlayMusic
            | BlockKind::StopMusic
            | BlockKind::CameraShake
            | BlockKind::Particles
            | BlockKind::CustomParticles => BlockCat::Data,
            BlockKind::HttpGet | BlockKind::HttpPost | BlockKind::OpenUrl => BlockCat::Net,
            BlockKind::RunLua | BlockKind::LuaCall | BlockKind::LuaSetGlobal => BlockCat::Lua,
        }
    }

    pub fn is_event(self) -> bool {
        self.cat() == BlockCat::Event
    }

    /// Событие с полями ввода (имя переменной, свойство, сигнал): рисуется высоким кирпичиком с «чипами».
    pub fn has_params(self) -> bool {
        matches!(
            self,
            BlockKind::OnTouchMove
                | BlockKind::OnVarChanged
                | BlockKind::OnPropChanged
                | BlockKind::OnSignal
        )
    }

    pub fn opens_scope(self) -> bool {
        matches!(
            self,
            BlockKind::Repeat | BlockKind::Forever | BlockKind::If | BlockKind::IfFloor
        )
    }

    pub fn default_block(self, default_target: &str) -> Block {
        let t = if default_target.is_empty() {
            "self"
        } else {
            default_target
        }
        .to_string();
        match self {
            BlockKind::OnStart
            | BlockKind::OnProcess
            | BlockKind::OnTap
            | BlockKind::OnPress
            | BlockKind::OnRelease
            | BlockKind::OnTouchMove
            | BlockKind::Forever
            | BlockKind::Else
            | BlockKind::End => Block {
                kind: self,
                target: String::new(),
                a: String::new(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::OnVarChanged => Block {
                kind: self,
                target: String::new(),
                a: "score".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::OnPropChanged => Block {
                kind: self,
                target: t,
                a: "value".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::OnSignal => Block {
                kind: self,
                target: t,
                a: "pressed".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetTexture => Block {
                kind: self,
                target: t,
                a: "res/images/".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetProp => Block {
                kind: self,
                target: t,
                a: "alpha".into(),
                b: "1".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::GetProp => Block {
                kind: self,
                target: t,
                a: "score".into(),
                b: "x".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::Intercept => Block {
                kind: self,
                target: t,
                a: "value".into(),
                b: "n_val".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::ExportVar => Block {
                kind: self,
                target: String::new(),
                a: "speed".into(),
                b: "float".into(),
                c: "200.0".into(),
                ..Default::default()
            },
            BlockKind::Bind => Block {
                kind: self,
                target: t,
                a: "value".into(),
                b: "hp".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::Emit => Block {
                kind: self,
                target: t,
                a: "my_signal".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::LoadRes => Block {
                kind: self,
                target: String::new(),
                a: "load".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::Wait => Block {
                kind: self,
                target: String::new(),
                a: "0.5".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::Repeat => Block {
                kind: self,
                target: String::new(),
                a: "10".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::If => Block {
                kind: self,
                a: "{score} == 10".into(),
                ..Default::default()
            },
            BlockKind::IfFloor => Block {
                kind: self,
                target: t,
                a: String::new(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetPos => Block {
                kind: self,
                target: t,
                a: "100".into(),
                b: "100".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::MoveBy => Block {
                kind: self,
                target: t,
                a: "5".into(),
                b: "0".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetSize => Block {
                kind: self,
                target: t,
                a: "160".into(),
                b: "60".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetText => Block {
                kind: self,
                target: t,
                a: "Привет!".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetFontSize => Block {
                kind: self,
                target: t,
                a: "20".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetColor => Block {
                kind: self,
                target: t,
                a: "#4c8df6".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetVisible => Block {
                kind: self,
                target: t,
                a: "true".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetRadius => Block {
                kind: self,
                target: t,
                a: "12".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetStroke => Block {
                kind: self,
                target: t,
                a: "2".into(),
                b: "#000000".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetShadow => Block {
                kind: self,
                target: t,
                a: "8".into(),
                b: "#000000".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetVar => Block {
                kind: self,
                target: String::new(),
                a: "score".into(),
                b: "0".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::AddVar => Block {
                kind: self,
                target: String::new(),
                a: "score".into(),
                b: "1".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::MoveSlide => Block {
                kind: self,
                target: t,
                a: "0".into(),
                b: "0".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetCamera => Block {
                kind: self,
                target: t,
                a: "1".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::CreateElem => Block {
                kind: self,
                target: "rect".into(),
                a: "100".into(),
                b: "100".into(),
                c: "#4c8df6".into(),
                ..Default::default()
            },
            BlockKind::CloneElem => Block {
                kind: self,
                target: t,
                a: "100".into(),
                b: "100".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::Spawn => Block {
                kind: self,
                target: t,
                a: "100".into(),
                b: "100".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::Destroy => Block {
                kind: self,
                target: t,
                a: String::new(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetFlip => Block {
                kind: self,
                target: t,
                a: "true".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::SetBar => Block {
                kind: self,
                target: t,
                a: "100".into(),
                b: "100".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::PlaySound => Block {
                kind: self,
                target: String::new(),
                a: "hit.wav".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::PlayMusic => Block {
                kind: self,
                target: String::new(),
                a: "music.mp3".into(),
                b: "1.0".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::StopMusic => Block {
                kind: self,
                target: String::new(),
                a: String::new(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::CameraShake => Block {
                kind: self,
                target: String::new(),
                a: "10".into(),
                b: "0.2".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::Particles => Block {
                kind: self,
                target: String::new(),
                a: "180".into(),
                b: "180".into(),
                c: "#ffcc33".into(),
                ..Default::default()
            },
            BlockKind::CustomParticles => Block {
                kind: self,
                target: "fountain".into(),
                a: "180".into(),
                b: "180".into(),
                c: "#ffcc33".into(),
                ..Default::default()
            },
            BlockKind::GoNode => Block {
                kind: self,
                target: String::new(),
                a: "node1".into(),
                b: "fade".into(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::RunLua => Block {
                kind: self,
                target: String::new(),
                a: "print('ok')".into(),
                b: String::new(),
                c: String::new(),
                ..Default::default()
            },
            BlockKind::Log => Block {
                kind: self,
                a: "Привет".into(),
                ..Default::default()
            },
            BlockKind::DoOnce | BlockKind::FlipFlop | BlockKind::RandomSwitch => Block {
                kind: self,
                ..Default::default()
            },
            BlockKind::While => Block {
                kind: self,
                a: "{score} < 10".into(),
                ..Default::default()
            },
            BlockKind::DAbs => Block {
                kind: self,
                a: "-5".into(),
                ..Default::default()
            },
            BlockKind::DMin | BlockKind::DMax => Block {
                kind: self,
                a: "1".into(),
                b: "10".into(),
                ..Default::default()
            },
            BlockKind::DClamp => Block {
                kind: self,
                a: "5".into(),
                b: "0".into(),
                c: "10".into(),
                ..Default::default()
            },
            BlockKind::Branch => Block {
                kind: self,
                a: "{score} > 0".into(),
                ..Default::default()
            },
            BlockKind::Sequence => Block {
                kind: self,
                ..Default::default()
            },
            BlockKind::DVar => Block {
                kind: self,
                a: "score".into(),
                ..Default::default()
            },
            BlockKind::DProp => Block {
                kind: self,
                target: t,
                a: "x".into(),
                ..Default::default()
            },
            BlockKind::DMath => Block {
                kind: self,
                a: "1".into(),
                b: "1".into(),
                c: "+".into(),
                ..Default::default()
            },
            BlockKind::DCompare => Block {
                kind: self,
                a: "score".into(),
                b: "10".into(),
                c: "==".into(),
                ..Default::default()
            },
            BlockKind::DLogic => Block {
                kind: self,
                a: "true".into(),
                b: "true".into(),
                c: "and".into(),
                ..Default::default()
            },
            BlockKind::DNot => Block {
                kind: self,
                a: "false".into(),
                ..Default::default()
            },
            BlockKind::DRand => Block {
                kind: self,
                a: "1".into(),
                b: "10".into(),
                ..Default::default()
            },
            BlockKind::DLit => Block {
                kind: self,
                a: "10".into(),
                ..Default::default()
            },
            BlockKind::DConcat => Block {
                kind: self,
                a: "Счёт: ".into(),
                b: "score".into(),
                ..Default::default()
            },
            BlockKind::HttpGet => Block {
                kind: self,
                a: "https://api.example.com/data".into(),
                b: "response".into(),
                ..Default::default()
            },
            BlockKind::HttpPost => Block {
                kind: self,
                target: "https://api.example.com/post".into(),
                a: r#"{"score":10}"#.into(),
                b: "response".into(),
                ..Default::default()
            },
            BlockKind::OpenUrl => Block {
                kind: self,
                a: "https://example.com".into(),
                ..Default::default()
            },
            BlockKind::DHttpResp | BlockKind::DHttpStatus => Block {
                kind: self,
                ..Default::default()
            },
            BlockKind::LuaCall => Block {
                kind: self,
                a: "my_func".into(),
                b: "".into(),
                c: "res".into(),
                ..Default::default()
            },
            BlockKind::LuaSetGlobal => Block {
                kind: self,
                a: "my_var".into(),
                b: "100".into(),
                ..Default::default()
            },
            BlockKind::DLuaExpr => Block {
                kind: self,
                a: "math.sin(_time)".into(),
                ..Default::default()
            },
        }
    }
}

pub const ALL_BLOCKS: [BlockKind; 76] = [
    // События
    BlockKind::OnStart,
    BlockKind::OnProcess,
    BlockKind::OnTap,
    BlockKind::OnPress,
    BlockKind::OnRelease,
    BlockKind::OnTouchMove,
    BlockKind::OnVarChanged,
    BlockKind::OnPropChanged,
    BlockKind::OnSignal,
    // Управление потоком
    BlockKind::Sequence,
    BlockKind::If,
    BlockKind::IfFloor,
    BlockKind::FlipFlop,
    BlockKind::DoOnce,
    BlockKind::RandomSwitch,
    BlockKind::Repeat,
    BlockKind::While,
    BlockKind::Forever,
    BlockKind::Wait,
    BlockKind::LoadRes,
    BlockKind::Log,
    // Объект, текст, тень
    BlockKind::SetPos,
    BlockKind::MoveBy,
    BlockKind::MoveSlide,
    BlockKind::SetSize,
    BlockKind::SetText,
    BlockKind::SetFontSize,
    BlockKind::SetColor,
    BlockKind::SetVisible,
    BlockKind::SetRadius,
    BlockKind::SetStroke,
    BlockKind::SetShadow,
    BlockKind::SetFlip,
    BlockKind::SetBar,
    BlockKind::SetTexture,
    BlockKind::SetProp,
    BlockKind::SetCamera,
    BlockKind::CreateElem,
    BlockKind::CloneElem,
    BlockKind::Spawn,
    BlockKind::Destroy,
    // Переменные, сцена и эффекты
    BlockKind::SetVar,
    BlockKind::AddVar,
    BlockKind::Intercept,
    BlockKind::ExportVar,
    BlockKind::Bind,
    BlockKind::Emit,
    BlockKind::GoNode,
    BlockKind::PlaySound,
    BlockKind::PlayMusic,
    BlockKind::StopMusic,
    BlockKind::CameraShake,
    BlockKind::Particles,
    BlockKind::CustomParticles,
    // Интернет
    BlockKind::HttpGet,
    BlockKind::HttpPost,
    BlockKind::OpenUrl,
    // Lua
    BlockKind::RunLua,
    BlockKind::LuaCall,
    BlockKind::LuaSetGlobal,
    // Чистые узлы данных
    BlockKind::DVar,
    BlockKind::DProp,
    BlockKind::DLit,
    BlockKind::DMath,
    BlockKind::DCompare,
    BlockKind::DLogic,
    BlockKind::DNot,
    BlockKind::DRand,
    BlockKind::DAbs,
    BlockKind::DMin,
    BlockKind::DMax,
    BlockKind::DClamp,
    BlockKind::DConcat,
    BlockKind::DHttpResp,
    BlockKind::DHttpStatus,
    BlockKind::DLuaExpr,
];

fn lua_target(t: &str) -> String {
    let t = t.trim();
    if t.is_empty() || t == "self" {
        "self".to_string()
    } else if t == "events" || t == "global" {
        "events".to_string()
    } else if let Some(e) = field_expr(t) {
        // «=выражение»: имя элемента (строка) или сам объект
        format!("_pn_tg{e}")
    } else if t.contains('{') {
        format!("ready({})", lua_tmpl(t))
    } else {
        format!("ready({})", quote(t))
    }
}

/// Заголовок обработчика касания: свой объект — `function onTap()`, другой объект — `ready("имя").onTap = function()`.
fn touch_head(target: &str, handler: &str, args: &str) -> String {
    let t = target.trim();
    if t.is_empty() || t == "self" {
        format!("function {handler}({args})\n")
    } else {
        format!("{}.{handler} = function({args})\n", lua_target(t))
    }
}

/// Имя (свойства, сигнала, ноды…) как Lua-строка: `x`, `={prop}`, `hp_{n}`.
fn lua_name(v: &str) -> String {
    lua_tmpl(v.trim())
}

/// Имя переменной: обычное — как есть, динамическое (`={expr}` или `v{n}`) — через `_G[...]`.
fn lua_var(v: &str) -> Option<String> {
    let t = v.trim();
    if t.is_empty() {
        None
    } else if lua_ident_path(t) {
        Some(t.to_string())
    } else if field_expr(t).is_some() || t.contains('{') {
        Some(format!("_G[{}]", lua_tmpl(t)))
    } else {
        None
    }
}

/// Булево значение поля: true/false/0/1, `=выражение` или `{переменная}`.
fn lua_bool(v: &str) -> String {
    let t = v.trim();
    if t == "false" || t == "0" {
        "false".into()
    } else if let Some(e) = field_expr(t) {
        format!("_pn_bool{e}")
    } else if t.starts_with('{') && t.ends_with('}') && t.len() > 2 {
        format!("_pn_bool({})", &t[1..t.len() - 1])
    } else {
        "true".into()
    }
}

/// Выражение Lua из поля блока: «=hp * 2» (знак «=» впереди). Пусто, если это не выражение.
fn field_expr(v: &str) -> Option<String> {
    let e = v.trim().strip_prefix('=')?.trim();
    // «={имя}» — то же, что «=имя»
    let e = match e.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        Some(inner) if !inner.contains(['{', '}']) => inner.trim(),
        _ => e,
    };
    if e.is_empty() {
        None
    } else {
        Some(format!("({e})"))
    }
}

/// Строка для Lua: обычный текст берётся в кавычки, «=выражение» вычисляется и превращается в строку.
fn lua_str(v: &str) -> String {
    match field_expr(v) {
        Some(e) => format!("tostring{e}"),
        None => quote(v),
    }
}

/// Строка с подстановками: `res/images/{score}.png` → "res/images/" .. tostring(score) .. ".png".
/// Внутри {…} — любое выражение Lua (score, value, hp + 1). Лишние « .. » рядом со скобками убираются.
fn lua_tmpl(v: &str) -> String {
    let t = v.trim();
    if field_expr(t).is_some() || !t.contains('{') {
        return lua_str(t);
    }
    let mut parts: Vec<String> = Vec::new();
    let mut lit = String::new();
    let mut chars = t.chars().peekable();
    let flush = |lit: &mut String, parts: &mut Vec<String>, trim_end: bool, trim_start: bool| {
        let mut l = std::mem::take(lit);
        if trim_start {
            if let Some(r) = l.trim_start().strip_prefix("..") {
                l = r.trim_start().to_string();
            }
        }
        if trim_end {
            if let Some(r) = l.trim_end().strip_suffix("..") {
                l = r.trim_end().to_string();
            }
        }
        if !l.is_empty() {
            parts.push(quote(&l));
        }
    };
    let mut after_expr = false;
    while let Some(c) = chars.next() {
        if c == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                lit.push('{');
                continue;
            }
            let mut e = String::new();
            let mut closed = false;
            for d in chars.by_ref() {
                if d == '}' {
                    closed = true;
                    break;
                }
                e.push(d);
            }
            if !closed {
                lit.push('{');
                lit.push_str(&e);
                continue;
            }
            flush(&mut lit, &mut parts, true, after_expr);
            let e = e.trim();
            parts.push(if e.is_empty() {
                quote("")
            } else {
                format!("tostring({e})")
            });
            after_expr = true;
        } else {
            lit.push(c);
        }
    }
    flush(&mut lit, &mut parts, false, after_expr);
    if parts.is_empty() {
        quote("")
    } else {
        parts.join(" .. ")
    }
}

/// Условие в одну строку, как в Rust: `{score} > 0`, `{hp} <= 10 && {alive}`, `!{dead}`, `{a} != {b}`.
/// `{выражение}` — переменная или любое выражение Lua; `&&`, `||`, `!`, `!=` переводятся в Lua.
/// Обычный Lua (`score > 0 and hp < 5`) тоже работает. Текст в кавычках не трогается.
pub fn lua_cond(v: &str) -> String {
    let t = v.trim();
    let t = t.strip_prefix('=').map(str::trim).unwrap_or(t);
    if t.is_empty() {
        return "true".into();
    }
    let ch: Vec<char> = t.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut quote_ch: Option<char> = None;
    while i < ch.len() {
        let c = ch[i];
        if let Some(q) = quote_ch {
            out.push(c);
            if c == '\\' && i + 1 < ch.len() {
                out.push(ch[i + 1]);
                i += 1;
            } else if c == q {
                quote_ch = None;
            }
            i += 1;
            continue;
        }
        match c {
            '"' | '\'' => {
                quote_ch = Some(c);
                out.push(c);
            }
            '{' => {
                if let Some(end) = ch[i + 1..].iter().position(|&d| d == '}') {
                    let e: String = ch[i + 1..i + 1 + end].iter().collect();
                    let e = e.trim();
                    if e.is_empty() {
                        out.push_str("nil");
                    } else if lua_ident_path(e) {
                        out.push_str(e);
                    } else {
                        out.push_str(&format!("({e})"));
                    }
                    i += end + 2;
                    continue;
                }
                out.push(c);
            }
            '&' if ch.get(i + 1) == Some(&'&') => {
                out.truncate(out.trim_end().len());
                out.push_str(" and ");
                i += 2;
                while ch.get(i) == Some(&' ') {
                    i += 1;
                }
                continue;
            }
            '|' if ch.get(i + 1) == Some(&'|') => {
                out.truncate(out.trim_end().len());
                out.push_str(" or ");
                i += 2;
                while ch.get(i) == Some(&' ') {
                    i += 1;
                }
                continue;
            }
            '!' if ch.get(i + 1) == Some(&'=') => {
                out.push_str("~=");
                i += 2;
                continue;
            }
            '!' => out.push_str("not "),
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

fn lua_ident_path(v: &str) -> bool {
    let t = v.trim();
    !t.is_empty()
        && t.split('.').all(|p| {
            !p.is_empty()
                && !p.chars().next().unwrap().is_ascii_digit()
                && p.chars().all(|c| c.is_alphanumeric() || c == '_')
        })
}

fn lua_val(v: &str) -> String {
    let t = v.trim();
    if t.is_empty() {
        return "0".to_string();
    }
    if let Some(e) = field_expr(t) {
        return e;
    }
    if t == "true" || t == "false" || t.parse::<f64>().is_ok() {
        return t.to_string();
    }
    if (t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')) {
        return t.to_string();
    }
    quote(t)
}

fn lua_expr(v: &str) -> String {
    let t = v.trim();
    if let Some(e) = field_expr(t) {
        return e;
    }
    if t.is_empty() {
        "0".to_string()
    } else {
        t.to_string()
    }
}

fn emit_stmt(b: &Block, out: &mut String, indent: usize) {
    let pad = || "  ".repeat(indent);
    match b.kind {
        BlockKind::OnStart
        | BlockKind::OnProcess
        | BlockKind::OnTap
        | BlockKind::OnPress
        | BlockKind::OnRelease
        | BlockKind::OnTouchMove
        | BlockKind::OnVarChanged
        | BlockKind::OnPropChanged
        | BlockKind::OnSignal => {}
        BlockKind::SetTexture => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.texture = {}\n", pad(), lua_tmpl(b.a.trim()));
        }
        BlockKind::SetProp => {
            let tg = lua_target(&b.target);
            let prop = b.a.trim();
            if !prop.is_empty() {
                *out += &format!("{}{tg}[{}] = {}\n", pad(), lua_name(prop), lua_val(&b.b));
            }
        }
        BlockKind::GetProp => {
            // a — имя переменной, b — свойство цели
            let tg = lua_target(&b.target);
            let (var, prop) = (b.a.trim(), b.b.trim());
            if let (Some(var), false) = (lua_var(var), prop.is_empty()) {
                *out += &format!("{}{var} = {tg}[{}]\n", pad(), lua_name(prop));
            }
        }
        BlockKind::Intercept => {
            // a — свойство цели, b — локальная переменная ноды
            let tg = lua_target(&b.target);
            let (prop, var) = (b.a.trim(), b.b.trim());
            if lua_ident_path(var) && !prop.is_empty() {
                *out += &format!(
                    "{}_node_set({}, {tg}[{}])\n",
                    pad(),
                    quote(var),
                    lua_name(prop)
                );
                *out += &format!(
                    "{}{tg}:watch({}, function(value) _node_set({}, value) end)\n",
                    pad(),
                    lua_name(prop),
                    quote(var)
                );
            }
        }
        BlockKind::ExportVar => {
            let name = b.a.trim();
            let ty = b.b.trim().to_ascii_lowercase();
            let def = b.c.trim();
            if lua_ident_path(name) {
                let val = match ty.as_str() {
                    "bool" => {
                        if def == "true" || def == "1" || def == "да" {
                            "true".into()
                        } else {
                            "false".into()
                        }
                    }
                    "int" => def
                        .parse::<i64>()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|_| "0".into()),
                    "float" => def
                        .parse::<f64>()
                        .map(|n| format!("{n}"))
                        .unwrap_or_else(|_| "0.0".into()),
                    "string" | "str" => quote(def),
                    _ => {
                        if def.is_empty() {
                            "nil".into()
                        } else if def == "true" || def == "false" || def.parse::<f64>().is_ok() {
                            def.to_string()
                        } else {
                            quote(def)
                        }
                    }
                };
                *out += &format!("{}if {name} == nil then {name} = {val} end\n", pad());
            }
        }
        BlockKind::Bind => {
            let tg = lua_target(&b.target);
            if !b.a.trim().is_empty() && !b.b.trim().is_empty() {
                *out += &format!(
                    "{}{tg}:bind({}, {})\n",
                    pad(),
                    lua_name(&b.a),
                    lua_name(&b.b)
                );
            }
        }
        BlockKind::Emit => {
            let tg = lua_target(&b.target);
            if !b.a.trim().is_empty() {
                if b.b.trim().is_empty() {
                    *out += &format!("{}{tg}:emit({})\n", pad(), lua_name(&b.a));
                } else {
                    *out += &format!(
                        "{}{tg}:emit({}, {})\n",
                        pad(),
                        lua_name(&b.a),
                        lua_val(&b.b)
                    );
                }
            }
        }
        BlockKind::LoadRes => {
            *out += &format!(
                "{}load_resources(\"{}\")\n",
                pad(),
                b.a.trim().replace(['"', '\\'], "")
            );
        }
        BlockKind::Wait => {
            *out += &format!("{}wait({})\n", pad(), lua_expr(&b.a));
        }
        // управляющие и «чистые» узлы разбираются в emit_chain / expr
        BlockKind::Repeat
        | BlockKind::Forever
        | BlockKind::If
        | BlockKind::IfFloor
        | BlockKind::Else
        | BlockKind::End
        | BlockKind::Branch
        | BlockKind::Sequence
        | BlockKind::Log
        | BlockKind::DoOnce
        | BlockKind::FlipFlop
        | BlockKind::While
        | BlockKind::RandomSwitch
        | BlockKind::DAbs
        | BlockKind::DMin
        | BlockKind::DMax
        | BlockKind::DClamp => {}
        BlockKind::DVar
        | BlockKind::DProp
        | BlockKind::DMath
        | BlockKind::DCompare
        | BlockKind::DLogic
        | BlockKind::DNot
        | BlockKind::DRand
        | BlockKind::DLit
        | BlockKind::DConcat
        | BlockKind::DHttpResp
        | BlockKind::DHttpStatus
        | BlockKind::DLuaExpr => {}
        BlockKind::SetPos => {
            let tg = lua_target(&b.target);
            *out += &format!(
                "{}{tg}.x = {}\n{}{tg}.y = {}\n",
                pad(),
                lua_expr(&b.a),
                pad(),
                lua_expr(&b.b)
            );
        }
        BlockKind::MoveBy => {
            let tg = lua_target(&b.target);
            *out += &format!(
                "{}{tg}.x = {tg}.x + ({})\n{}{tg}.y = {tg}.y + ({})\n",
                pad(),
                lua_expr(&b.a),
                pad(),
                lua_expr(&b.b)
            );
        }
        BlockKind::SetSize => {
            let tg = lua_target(&b.target);
            *out += &format!(
                "{}{tg}.w = {}\n{}{tg}.h = {}\n",
                pad(),
                lua_expr(&b.a),
                pad(),
                lua_expr(&b.b)
            );
        }
        BlockKind::SetText => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.text = {}\n", pad(), lua_str(&b.a));
        }
        BlockKind::SetFontSize => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.font_size = {}\n", pad(), lua_expr(&b.a));
        }
        BlockKind::SetColor => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.color = {}\n", pad(), lua_str(b.a.trim()));
        }
        BlockKind::SetVisible => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.visible = {}\n", pad(), lua_bool(&b.a));
        }
        BlockKind::SetRadius => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.radius = {}\n", pad(), lua_expr(&b.a));
        }
        BlockKind::SetStroke => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.text_stroke = {}\n", pad(), lua_expr(&b.a));
            if !b.b.trim().is_empty() {
                *out += &format!(
                    "{}{tg}.text_stroke_color = {}\n",
                    pad(),
                    lua_str(b.b.trim())
                );
            }
        }
        BlockKind::SetShadow => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.shadow = {}\n", pad(), lua_expr(&b.a));
            if !b.b.trim().is_empty() {
                *out += &format!("{}{tg}.shadow_color = {}\n", pad(), lua_str(b.b.trim()));
            }
        }
        BlockKind::SetVar => {
            if let Some(name) = lua_var(&b.a) {
                *out += &format!("{}{name} = {}\n", pad(), lua_val(&b.b));
            }
        }
        BlockKind::AddVar => {
            if let Some(name) = lua_var(&b.a) {
                *out += &format!(
                    "{}{name} = (tonumber({name}) or 0) + ({})\n",
                    pad(),
                    lua_expr(&b.b)
                );
            }
        }
        BlockKind::MoveSlide => {
            let tg = lua_target(&b.target);
            *out += &format!(
                "{}{tg}:move_and_slide({}, {})\n",
                pad(),
                lua_expr(&b.a),
                lua_expr(&b.b)
            );
        }
        BlockKind::SetCamera => {
            let tg = lua_target(&b.target);
            *out += &format!(
                "{}camera.target = {tg}\ncamera.zoom = {}\n",
                pad(),
                lua_expr(&b.a)
            );
        }
        BlockKind::CreateElem => {
            let kind = if b.target.trim().is_empty() {
                "rect"
            } else {
                b.target.trim()
            };
            *out += &format!(
                "{}create({}, {}, {}, nil, nil, {})\n",
                pad(),
                lua_name(kind),
                lua_expr(&b.a),
                lua_expr(&b.b),
                lua_val(&b.c)
            );
        }
        BlockKind::CloneElem | BlockKind::Spawn => {
            let tg = lua_target(&b.target);
            *out += &format!(
                "{}clone({tg}, {}, {})\n",
                pad(),
                lua_expr(&b.a),
                lua_expr(&b.b)
            );
        }
        BlockKind::Destroy => {
            let tg = lua_target(&b.target);
            *out += &format!("{}destroy({tg})\n", pad());
        }
        BlockKind::SetFlip => {
            let tg = lua_target(&b.target);
            *out += &format!("{}{tg}.flip_h = {}\n", pad(), lua_bool(&b.a));
        }
        BlockKind::SetBar => {
            let tg = lua_target(&b.target);
            *out += &format!(
                "{}{tg}.value = {}\n{}{tg}.max_value = {}\n",
                pad(),
                lua_expr(&b.a),
                pad(),
                lua_expr(&b.b)
            );
        }
        BlockKind::CameraShake => {
            *out += &format!(
                "{}camera.shake({}, {})\n",
                pad(),
                lua_expr(&b.a),
                lua_expr(&b.b)
            );
        }
        BlockKind::Particles => {
            *out += &format!(
                "{}particles({}, {}, {}, 14)\n",
                pad(),
                lua_expr(&b.a),
                lua_expr(&b.b),
                lua_val(&b.c)
            );
        }
        BlockKind::CustomParticles => {
            let st = if b.target.trim().is_empty() {
                "burst"
            } else {
                b.target.trim()
            };
            *out += &format!(
                "{}particles_preset({}, {}, {}, {})\n",
                pad(),
                lua_expr(&b.a),
                lua_expr(&b.b),
                lua_name(st),
                lua_val(&b.c)
            );
        }
        BlockKind::PlaySound => {
            *out += &format!("{}play_sound({})\n", pad(), lua_val(&b.a));
        }
        BlockKind::PlayMusic => {
            let vol = if b.b.trim().is_empty() {
                "1.0".to_string()
            } else {
                lua_expr(&b.b)
            };
            *out += &format!("{}play_music({}, {})\n", pad(), lua_val(&b.a), vol);
        }
        BlockKind::StopMusic => {
            *out += &format!("{}stop_music()\n", pad());
        }
        BlockKind::GoNode => {
            let fx = if b.b.trim().is_empty() {
                "fade"
            } else {
                b.b.trim()
            };
            *out += &format!("{}go({}, {})\n", pad(), lua_name(&b.a), lua_name(fx));
        }
        BlockKind::RunLua => {
            *out += &format!("{}{}\n", pad(), b.a);
        }
        BlockKind::LuaCall => {
            let fn_name = b.a.trim();
            if lua_ident_path(fn_name) {
                let args = b.b.trim();
                let dst = b.c.trim();
                if lua_ident_path(dst) {
                    *out += &format!("{}{dst} = {fn_name}({args})\n", pad());
                } else {
                    *out += &format!("{}{fn_name}({args})\n", pad());
                }
            }
        }
        BlockKind::LuaSetGlobal => {
            let name = b.a.trim();
            if lua_ident_path(name) {
                *out += &format!("{}{name} = {}\n", pad(), lua_val(&b.b));
            }
        }
        BlockKind::OpenUrl => {
            *out += &format!("{}open_url({})\n", pad(), lua_str(&b.a));
        }
        BlockKind::HttpGet | BlockKind::HttpPost => {}
    }
}

// ───────────────────────── Blueprint-граф ─────────────────────────

/// Как редактируется поле узла.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FT {
    /// Текст/число/выражение — ввод с клавиатуры.
    Text,
    /// Код Lua (многострочный редактор).
    Code,
    /// Выбор из списка: 0 свойство, 1 объект, 2 переменная, 3 сигнал, 4 нода, 5 эффект перехода.
    Pick(u8),
    /// Переключатель по кругу.
    Cycle(&'static [&'static str]),
    /// Только показ (параметры события, не редактируются).
    Param,
}

/// Поле (пин) узла. `idx`: 0 — target, 1 — a, 2 — b, 3 — c. `pin` — к полю можно подключить провод данных.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub idx: u8,
    pub label: &'static str,
    pub ft: FT,
    pub pin: bool,
    pub hint: &'static str,
}

pub const OPS_CMP: &[&str] = &["==", "!=", ">", "<", ">=", "<="];
pub const OPS_MATH: &[&str] = &["+", "-", "*", "/", "//", "%", "**"];
const OPS_LOGIC: &[&str] = &["and", "or"];
const BOOLS: &[&str] = &["true", "false"];
const TYPES: &[&str] = &["float", "int", "bool", "String"];

const fn fd(idx: u8, label: &'static str, ft: FT, pin: bool, hint: &'static str) -> Field {
    Field {
        idx,
        label,
        ft,
        pin,
        hint,
    }
}

/// Список полей узла в порядке показа.
pub fn fields(kind: BlockKind) -> Vec<Field> {
    use BlockKind as K;
    let tg = fd(0, "Объект", FT::Pick(1), true, "");
    match kind {
        K::OnTap | K::OnPress | K::OnRelease => vec![fd(
            0,
            "Объект",
            FT::Pick(1),
            false,
            "Чьё нажатие ловить (пусто или self — этот объект)",
        )],
        K::OnStart | K::OnProcess | K::StopMusic | K::Forever | K::Sequence | K::Else | K::End => {
            vec![]
        }
        K::OnTouchMove => vec![fd(1, "x, y, dx, dy", FT::Param, false, "")],
        K::OnVarChanged => vec![
            fd(1, "Переменная", FT::Pick(2), false, ""),
            fd(0, "value, old", FT::Param, false, ""),
        ],
        K::OnPropChanged => vec![
            tg,
            fd(1, "Свойство", FT::Pick(0), false, ""),
            fd(0, "value, old", FT::Param, false, ""),
        ],
        K::OnSignal => vec![
            tg,
            fd(1, "Сигнал", FT::Pick(3), false, ""),
            fd(0, "value, old", FT::Param, false, ""),
        ],
        K::LoadRes => vec![fd(
            1,
            "Перем. %",
            FT::Text,
            false,
            "Переменная для процентов",
        )],
        K::Wait => vec![fd(1, "Секунд", FT::Text, true, "Секунды")],
        K::Repeat => vec![fd(1, "Раз", FT::Text, true, "Сколько раз (номер повтора: i)")],
        K::If | K::Branch => vec![fd(
            1,
            "Условие",
            FT::Text,
            true,
            "Условие в одну строку: {score} > 0, {hp} <= 10 && {alive}, !{dead}",
        )],
        K::While => vec![fd(1, "Условие", FT::Text, true, "Пока условие верно")],
        K::Log => vec![fd(1, "Текст", FT::Text, true, "Что вывести в консоль")],
        K::DoOnce | K::FlipFlop | K::RandomSwitch => vec![],
        K::DAbs => vec![fd(1, "A", FT::Text, true, "A")],
        K::DMin | K::DMax => vec![
            fd(1, "A", FT::Text, true, "A"),
            fd(2, "B", FT::Text, true, "B"),
        ],
        K::DClamp => vec![
            fd(1, "Значение", FT::Text, true, "Значение"),
            fd(2, "Мин", FT::Text, true, "Мин"),
            fd(3, "Макс", FT::Text, true, "Макс"),
        ],
        K::IfFloor | K::Destroy => vec![tg],
        K::SetPos => vec![
            tg,
            fd(1, "X", FT::Text, true, "X"),
            fd(2, "Y", FT::Text, true, "Y"),
        ],
        K::MoveBy | K::MoveSlide => vec![
            tg,
            fd(1, "dX", FT::Text, true, "dX"),
            fd(2, "dY", FT::Text, true, "dY"),
        ],
        K::Spawn | K::CloneElem => vec![
            tg,
            fd(1, "X", FT::Text, true, "X"),
            fd(2, "Y", FT::Text, true, "Y"),
        ],
        K::SetSize => vec![
            tg,
            fd(1, "Ширина", FT::Text, true, "Ширина"),
            fd(2, "Высота", FT::Text, true, "Высота"),
        ],
        K::SetText => vec![
            tg,
            fd(1, "Текст", FT::Text, true, "Текст (можно {переменная})"),
        ],
        K::SetFontSize => vec![tg, fd(1, "Размер", FT::Text, true, "Размер текста")],
        K::SetRadius => vec![tg, fd(1, "Радиус", FT::Text, true, "Скругление")],
        K::SetColor => vec![tg, fd(1, "Цвет", FT::Text, true, "Цвет (#HEX)")],
        K::SetVisible => vec![tg, fd(1, "Виден", FT::Cycle(BOOLS), true, "")],
        K::SetFlip => vec![tg, fd(1, "Зеркало", FT::Cycle(BOOLS), true, "")],
        K::SetStroke | K::SetShadow => vec![
            tg,
            fd(1, "Размер", FT::Text, true, "Размер"),
            fd(2, "Цвет", FT::Text, true, "Цвет (HEX)"),
        ],
        K::SetVar | K::AddVar => vec![
            fd(1, "Переменная", FT::Pick(2), true, ""),
            fd(
                2,
                "Значение",
                FT::Text,
                true,
                "Значение (число, текст или =выражение)",
            ),
        ],
        K::SetBar => vec![
            tg,
            fd(1, "Значение", FT::Text, true, "Значение"),
            fd(2, "Максимум", FT::Text, true, "Максимум"),
        ],
        K::SetCamera => vec![tg, fd(1, "Зум", FT::Text, true, "Зум камеры (1 = 100%)")],
        K::CreateElem => vec![
            fd(
                0,
                "Тип",
                FT::Text,
                false,
                "Тип (rect/circle/text/button/bar)",
            ),
            fd(1, "X", FT::Text, true, "X"),
            fd(2, "Y", FT::Text, true, "Y"),
            fd(3, "Цвет", FT::Text, true, "Цвет (#HEX) или текст"),
        ],
        K::SetTexture => vec![
            tg,
            fd(
                1,
                "Путь",
                FT::Text,
                true,
                "Путь: res/images/hero{score}.png — в {…} можно переменную",
            ),
        ],
        K::SetProp => vec![
            tg,
            fd(1, "Свойство", FT::Pick(0), true, ""),
            fd(
                2,
                "Значение",
                FT::Text,
                true,
                "Значение (число, текст или =выражение)",
            ),
        ],
        K::GetProp => vec![
            fd(1, "Переменная", FT::Pick(2), true, ""),
            tg,
            fd(2, "Свойство", FT::Pick(0), true, ""),
        ],
        K::Intercept => vec![
            tg,
            fd(1, "Свойство", FT::Pick(0), false, ""),
            fd(2, "Переменная", FT::Pick(2), false, ""),
        ],
        K::ExportVar => vec![
            fd(
                1,
                "Имя",
                FT::Text,
                false,
                "Имя переменной (speed, health...)",
            ),
            fd(2, "Тип", FT::Cycle(TYPES), false, ""),
            fd(3, "По умолч.", FT::Text, false, "Значение по умолчанию"),
        ],
        K::Bind => vec![
            tg,
            fd(1, "Свойство", FT::Pick(0), true, ""),
            fd(2, "Переменная", FT::Pick(2), true, ""),
        ],
        K::Emit => vec![
            tg,
            fd(1, "Сигнал", FT::Pick(3), true, ""),
            fd(
                2,
                "Значение",
                FT::Text,
                true,
                "Значение (необязательно, =выражение)",
            ),
        ],
        K::CameraShake => vec![
            fd(1, "Сила", FT::Text, true, "Сила тряски"),
            fd(2, "Время", FT::Text, true, "Время (сек)"),
        ],
        K::Particles => vec![
            fd(1, "X", FT::Text, true, "X"),
            fd(2, "Y", FT::Text, true, "Y"),
            fd(3, "Цвет", FT::Text, true, "Цвет (HEX)"),
        ],
        K::CustomParticles => vec![
            fd(
                0,
                "Стиль",
                FT::Text,
                false,
                "Стиль (burst/fountain/smoke/snow/square)",
            ),
            fd(1, "X", FT::Text, true, "X"),
            fd(2, "Y", FT::Text, true, "Y"),
            fd(3, "Цвет", FT::Text, true, "Цвет (HEX)"),
        ],
        K::PlaySound => vec![fd(1, "Звук", FT::Text, true, "Путь к звуку")],
        K::PlayMusic => vec![
            fd(1, "Музыка", FT::Text, true, "Путь к музыке"),
            fd(2, "Громкость", FT::Text, true, "Громкость (0..1)"),
        ],
        K::GoNode => vec![
            fd(1, "Нода", FT::Pick(4), true, ""),
            fd(2, "Эффект", FT::Pick(5), true, ""),
        ],
        K::RunLua => vec![fd(1, "Код", FT::Code, false, "Код Lua")],
        K::DVar => vec![fd(1, "Переменная", FT::Pick(2), true, "")],
        K::DProp => vec![tg, fd(1, "Свойство", FT::Pick(0), true, "")],
        K::DMath => vec![
            fd(1, "A", FT::Text, true, "A"),
            fd(3, "Знак", FT::Cycle(OPS_MATH), false, ""),
            fd(2, "B", FT::Text, true, "B"),
        ],
        K::DCompare => vec![
            fd(1, "A", FT::Text, true, "A"),
            fd(3, "Знак", FT::Cycle(OPS_CMP), false, ""),
            fd(2, "B", FT::Text, true, "B"),
            fd(
                0,
                "Ещё…",
                FT::Text,
                false,
                "Сколько угодно условий в одной строке: && {hp} > 3 || {x} == 2 && !{dead}",
            ),
        ],
        K::DLogic => vec![
            fd(1, "A", FT::Text, true, "A (true/false)"),
            fd(3, "Знак", FT::Cycle(OPS_LOGIC), false, ""),
            fd(2, "B", FT::Text, true, "B (true/false)"),
        ],
        K::DNot => vec![fd(1, "Значение", FT::Text, true, "true/false")],
        K::DRand => vec![
            fd(1, "От", FT::Text, true, "От"),
            fd(2, "До", FT::Text, true, "До"),
        ],
        K::DLit => vec![fd(
            1,
            "Значение",
            FT::Text,
            false,
            "Число, текст, true/false",
        )],
        K::DConcat => vec![
            fd(1, "A", FT::Text, true, "A"),
            fd(2, "B", FT::Text, true, "B"),
        ],
        K::HttpGet => vec![
            fd(
                1,
                "URL",
                FT::Text,
                true,
                "Адрес: https://... (можно {переменная})",
            ),
            fd(2, "В перем.", FT::Pick(2), true, "Переменная для ответа"),
        ],
        K::HttpPost => vec![
            fd(0, "URL", FT::Text, false, "Адрес: https://..."),
            fd(1, "Тело", FT::Text, true, "Тело запроса (JSON или текст)"),
            fd(2, "В перем.", FT::Pick(2), true, "Переменная для ответа"),
        ],
        K::OpenUrl => vec![fd(1, "URL", FT::Text, true, "Ссылка: https://...")],
        K::DHttpResp | K::DHttpStatus => vec![],
        K::LuaCall => vec![
            fd(1, "Функция", FT::Text, false, "Имя Lua-функции"),
            fd(
                2,
                "Аргументы",
                FT::Text,
                true,
                "Аргументы через запятую (необязательно)",
            ),
            fd(
                3,
                "Результат в",
                FT::Pick(2),
                true,
                "Переменная для результата (необязательно)",
            ),
        ],
        K::LuaSetGlobal => vec![
            fd(
                1,
                "Имя Lua",
                FT::Text,
                false,
                "Имя глобальной переменной Lua",
            ),
            fd(2, "Значение", FT::Text, true, "Значение или =выражение"),
        ],
        K::DLuaExpr => vec![fd(
            1,
            "Выражение",
            FT::Text,
            false,
            "Любое Lua-выражение, например math.sin(_time)",
        )],
    }
}

/// Имена exec-выходов узла (белые «стрелки» Blueprint).
pub fn exec_outs(kind: BlockKind) -> &'static [&'static str] {
    use BlockKind as K;
    match kind {
        K::Repeat => &["Тело", "Готово"],
        K::Forever => &["Тело"],
        K::While => &["Тело", "Готово"],
        K::FlipFlop => &["A", "B"],
        K::RandomSwitch => &["1", "2"],
        K::HttpGet | K::HttpPost => &["Сразу", "Ответ"],
        K::If | K::IfFloor | K::Branch => &["Да", "Нет", "Дальше"],
        K::Sequence => &["Выход 1", "Выход 2", "Выход 3"],
        k if is_pure(k) || matches!(k, K::Else | K::End) => &[],
        _ => &[""],
    }
}

pub fn is_pure(kind: BlockKind) -> bool {
    kind.cat() == BlockCat::Pure
}

/// У узла есть входной exec-пин (его можно «запустить» проводом).
pub fn has_exec_in(kind: BlockKind) -> bool {
    !kind.is_event() && !is_pure(kind) && !matches!(kind, BlockKind::Else | BlockKind::End)
}

pub fn field_get(b: &Block, idx: u8) -> &str {
    match idx {
        0 => &b.target,
        1 => &b.a,
        2 => &b.b,
        _ => &b.c,
    }
}
pub fn field_set(b: &mut Block, idx: u8, v: String) {
    match idx {
        0 => b.target = v,
        1 => b.a = v,
        2 => b.b = v,
        _ => b.c = v,
    }
}

pub fn next_id(bl: &[Block]) -> u32 {
    bl.iter().map(|b| b.id).max().unwrap_or(0) + 1
}
pub fn index_of(bl: &[Block], id: u32) -> Option<usize> {
    if id == 0 {
        None
    } else {
        bl.iter().position(|b| b.id == id)
    }
}

/// Удаляет узел и все провода, которые вели к нему.
pub fn remove_node(bl: &mut Vec<Block>, idx: usize) {
    if idx >= bl.len() {
        return;
    }
    let id = bl.remove(idx).id;
    for b in bl.iter_mut() {
        for o in b.out.iter_mut() {
            if *o == id {
                *o = 0;
            }
        }
        for o in b.extra_outs.iter_mut() {
            if *o == id {
                *o = 0;
            }
        }
        for i in b.ins.iter_mut() {
            if *i == id {
                *i = 0;
            }
        }
    }
}

/// Переводит старый плоский список блоков (с «Конец блока») в граф: события становятся «шапками»,
/// цепочки — exec-проводами. Если граф уже есть, ничего не делает.
pub fn migrate(old: &[Block]) -> Vec<Block> {
    if old.iter().all(|b| b.id != 0) {
        return old.to_vec();
    }
    let mut res: Vec<Block> = Vec::new();
    let mut stack: Vec<(usize, BlockKind)> = Vec::new();
    let mut tail: Option<(usize, usize)> = None;
    let mut row: i32 = -1;
    let mut col = 0usize;
    let add = |res: &mut Vec<Block>, mut b: Block, row: i32, col: usize| -> usize {
        b.id = res.len() as u32 + 1;
        b.x = 30.0 + col as f32 * 240.0;
        b.y = 30.0 + row.max(0) as f32 * 190.0;
        res.push(b);
        res.len() - 1
    };
    for b in old {
        match b.kind {
            k if k.is_event() => {
                row += 1;
                col = 0;
                stack.clear();
                let i = add(&mut res, b.clone(), row, col);
                col += 1;
                tail = Some((i, 0));
            }
            BlockKind::Else => {
                if let Some(&(si, _)) = stack.last() {
                    tail = Some((si, 1));
                }
            }
            BlockKind::End => {
                if let Some((si, k)) = stack.pop() {
                    tail = match k {
                        BlockKind::Forever => None,
                        BlockKind::Repeat => Some((si, 1)),
                        _ => Some((si, 2)),
                    };
                }
            }
            _ => {
                if row < 0 {
                    row = 0;
                    let i = add(&mut res, BlockKind::OnStart.default_block(""), row, 0);
                    col = 1;
                    tail = Some((i, 0));
                }
                let i = add(&mut res, b.clone(), row, col);
                col += 1;
                if let Some((ti, slot)) = tail {
                    res[ti].out[slot] = res[i].id;
                }
                if b.kind.opens_scope() {
                    stack.push((i, b.kind));
                }
                tail = Some((i, 0));
            }
        }
    }
    res
}

/// Старый If с полями «A знак B» → одна строка условия `{A} знак B` (для показа в редакторе).
pub fn upgrade_if(b: &mut Block) {
    if b.kind == BlockKind::If && (!b.b.trim().is_empty() || !b.c.trim().is_empty()) {
        let op = if b.b.trim().is_empty() {
            "=="
        } else {
            b.b.trim()
        };
        let a = b.a.trim();
        let a = if lua_ident_path(a) {
            format!("{{{a}}}")
        } else {
            a.to_string()
        };
        let c = b.c.trim();
        let c = if c.parse::<f64>().is_ok()
            || c == "true"
            || c == "false"
            || c.starts_with('"')
            || c.starts_with('\'')
        {
            c.to_string()
        } else {
            format!("\"{c}\"")
        };
        b.a = format!("{a} {op} {c}");
        b.b.clear();
        b.c.clear();
    }
}

/// Подставляет в поля значения подключённых проводов (как «=выражение»).
fn resolve(g: &[Block], b: &Block) -> Block {
    let mut r = b.clone();
    for idx in 1..=3u8 {
        let link = b.ins[idx as usize - 1];
        if link != 0 {
            if let Some(src) = index_of(g, link) {
                let e = expr(g, &g[src], 0);
                field_set(&mut r, idx, format!("={e}"));
            }
        }
    }
    r
}

/// Дополнительные условия узла «Сравнить», записанные в одну строку: `&& {hp} > 3 || {x} == 2`.
/// Без ведущего `&&`/`||`/`and`/`or` условия соединяются через «и». Возвращает кусок Lua вида `and hp > 3 or x == 2`.
pub fn compare_tail(line: &str) -> Option<String> {
    let t = line.trim();
    if t.is_empty() {
        return None;
    }
    let lead =
        t.starts_with("&&") || t.starts_with("||") || t.starts_with("and ") || t.starts_with("or ");
    let src = if lead {
        t.to_string()
    } else {
        format!("&& {t}")
    };
    Some(lua_cond(&src).trim().to_string())
}

/// Lua-выражение «чистого» узла (рекурсивно по подключённым проводам).
fn expr(g: &[Block], b: &Block, depth: usize) -> String {
    if depth > 24 {
        return "nil".into();
    }
    let rb = {
        let mut r = b.clone();
        for idx in 1..=3u8 {
            let link = b.ins[idx as usize - 1];
            if link != 0 {
                if let Some(src) = index_of(g, link) {
                    let e = expr(g, &g[src], depth + 1);
                    field_set(&mut r, idx, format!("={e}"));
                }
            }
        }
        r
    };
    let (a, bb) = (lua_expr(&rb.a), lua_expr(&rb.b));
    match b.kind {
        BlockKind::DVar => lua_var(&rb.a).unwrap_or_else(|| "nil".into()),
        BlockKind::DProp => format!("{}[{}]", lua_target(&b.target), lua_name(&rb.a)),
        BlockKind::DMath => {
            let op = match b.c.trim() {
                "**" => "^",
                "" => "+",
                o => o,
            };
            format!("(({a}) {op} ({bb}))")
        }
        BlockKind::DCompare => {
            let op = match b.c.trim() {
                "!=" => "~=",
                "" => "==",
                o => o,
            };
            let base = format!("(({a}) {op} ({}))", lua_val(&rb.b));
            match compare_tail(&b.target) {
                Some(t) => format!("({base} {t})"),
                None => base,
            }
        }
        BlockKind::DLogic => format!(
            "(({a}) {} ({bb}))",
            if b.c.trim() == "or" { "or" } else { "and" }
        ),
        BlockKind::DNot => format!("(not ({a}))"),
        BlockKind::DRand => format!("rand({a}, {bb})"),
        BlockKind::DAbs => format!("math.abs({a})"),
        BlockKind::DMin => format!("math.min({a}, {bb})"),
        BlockKind::DMax => format!("math.max({a}, {bb})"),
        BlockKind::DClamp => format!("math.max({bb}, math.min({}, {a}))", lua_expr(&rb.c)),
        BlockKind::DLit => lua_val(&rb.a),
        BlockKind::DConcat => format!("(tostring({a}) .. tostring({bb}))"),
        BlockKind::DHttpResp => "http.last_response".into(),
        BlockKind::DHttpStatus => "http.last_status".into(),
        BlockKind::DLuaExpr => {
            let e = b.a.trim();
            if e.is_empty() {
                "nil".into()
            } else {
                format!("({e})")
            }
        }
        _ => "nil".into(),
    }
}

/// Предел размера скрипта: защита от взрывного роста, когда много веток сходится в одни и те же узлы.
const MAX_SCRIPT_LEN: usize = 600_000;

/// `seen` — только узлы текущего пути (защита от петель). После выхода из цепочки они снимаются, поэтому узел,
/// в который сходятся несколько веток (например «Перейти на ноду» после True и False), попадает в код в каждой из них.
fn emit_chain(
    g: &[Block],
    mut id: u32,
    ind: usize,
    out: &mut String,
    seen: &mut Vec<u32>,
    had_wait: &mut bool,
) {
    let base = seen.len();
    loop {
        if id == 0 || seen.contains(&id) || out.len() > MAX_SCRIPT_LEN {
            break;
        }
        let Some(ri) = index_of(g, id) else { break };
        seen.push(id);
        let raw = &g[ri];
        let b = resolve(g, raw);
        let pad = "  ".repeat(ind);
        match b.kind {
            BlockKind::Log => {
                *out += &format!("{pad}print({})\n", lua_val(&b.a));
                id = raw.out[0];
            }
            BlockKind::While => {
                *out += &format!("{pad}while {} do\n", lua_cond(&b.a));
                let mut hw = false;
                emit_chain(g, raw.out[0], ind + 1, out, seen, &mut hw);
                if !hw {
                    *out += &format!("{pad}  wait()\n");
                }
                *out += &format!("{pad}end\n");
                id = raw.out[1];
            }
            BlockKind::DoOnce => {
                let k = format!("_pn_once{}", raw.id);
                *out += &format!("{pad}if not {k} then\n{pad}  {k} = true\n");
                emit_chain(g, raw.out[0], ind + 1, out, seen, had_wait);
                *out += &format!("{pad}end\n");
                break;
            }
            BlockKind::FlipFlop | BlockKind::RandomSwitch => {
                if b.kind == BlockKind::FlipFlop {
                    let k = format!("_pn_flip{}", raw.id);
                    *out += &format!("{pad}{k} = not {k}\n{pad}if {k} then\n");
                } else {
                    *out += &format!("{pad}if math.random(2) == 1 then\n");
                }
                let mut hw = false;
                emit_chain(g, raw.out[0], ind + 1, out, seen, &mut hw);
                *out += &format!("{pad}else\n");
                emit_chain(g, raw.out[1], ind + 1, out, seen, &mut hw);
                *out += &format!("{pad}end\n");
                break;
            }
            BlockKind::Repeat => {
                *out += &format!("{pad}for _i = 1, tonumber({}) or 0 do\n", lua_expr(&b.a));
                // номер повтора (1, 2, 3...) доступен в теле как `i`: так копии можно разложить по `self.x + self.w * i`
                *out += &format!("{pad}  local i = _i\n");
                let mut hw = false;
                emit_chain(g, raw.out[0], ind + 1, out, seen, &mut hw);
                *out += &format!("{pad}end\n");
                id = raw.out[1];
            }
            BlockKind::Forever => {
                *out += &format!("{pad}while true do\n");
                let mut hw = false;
                emit_chain(g, raw.out[0], ind + 1, out, seen, &mut hw);
                if !hw {
                    *out += &format!("{pad}  wait()\n");
                }
                *out += &format!("{pad}end\n");
                break;
            }
            BlockKind::If | BlockKind::IfFloor | BlockKind::Branch => {
                let head = match b.kind {
                    // старый If с полями «A знак B» (b/c заполнены) — как раньше
                    BlockKind::If if !b.b.trim().is_empty() || !b.c.trim().is_empty() => {
                        let op = if b.b.trim() == "!=" {
                            "~="
                        } else if b.b.trim().is_empty() {
                            "=="
                        } else {
                            b.b.trim()
                        };
                        format!("({}) {} ({})", lua_expr(&b.a), op, lua_val(&b.c))
                    }
                    BlockKind::IfFloor => format!("{}:is_on_floor()", lua_target(&b.target)),
                    _ => lua_cond(&b.a),
                };
                *out += &format!("{pad}if {head} then\n");
                let mut hw = false;
                emit_chain(g, raw.out[0], ind + 1, out, seen, &mut hw);
                if raw.out[1] != 0 {
                    *out += &format!("{pad}else\n");
                    let mut hw2 = false;
                    emit_chain(g, raw.out[1], ind + 1, out, seen, &mut hw2);
                }
                *out += &format!("{pad}end\n");
                id = raw.out[2];
            }
            BlockKind::Sequence => {
                let n_outs = raw.out_count();
                for s in 0..n_outs.saturating_sub(1) {
                    emit_chain(g, raw.get_out(s), ind, out, seen, had_wait);
                }
                id = if n_outs > 0 {
                    raw.get_out(n_outs - 1)
                } else {
                    0
                };
            }
            BlockKind::HttpGet => {
                let url_expr = lua_tmpl(&b.a);
                let var = lua_var(&b.b);
                let has_cb = raw.out[1] != 0 || var.is_some();
                if has_cb {
                    *out += &format!("{pad}http.get({url_expr}, function(_resp, _status, _err)\n");
                    if let Some(var) = &var {
                        *out += &format!("{pad}  {var} = _resp\n");
                    }
                    let mut hw = false;
                    emit_chain(g, raw.out[1], ind + 1, out, seen, &mut hw);
                    *out += &format!("{pad}end)\n");
                } else {
                    *out += &format!("{pad}http.get({url_expr})\n");
                }
                id = raw.out[0];
            }
            BlockKind::HttpPost => {
                let url_expr = lua_tmpl(&b.target);
                let body_expr = lua_tmpl(&b.a);
                let var = lua_var(&b.b);
                let has_cb = raw.out[1] != 0 || var.is_some();
                if has_cb {
                    *out += &format!(
                        "{pad}http.post({url_expr}, {body_expr}, function(_resp, _status, _err)\n"
                    );
                    if let Some(var) = &var {
                        *out += &format!("{pad}  {var} = _resp\n");
                    }
                    let mut hw = false;
                    emit_chain(g, raw.out[1], ind + 1, out, seen, &mut hw);
                    *out += &format!("{pad}end)\n");
                } else {
                    *out += &format!("{pad}http.post({url_expr}, {body_expr})\n");
                }
                id = raw.out[0];
            }
            k if is_pure(k) || k.is_event() => break,
            _ => {
                if matches!(b.kind, BlockKind::Wait | BlockKind::LoadRes) {
                    *had_wait = true;
                }
                emit_stmt(&b, out, ind);
                id = raw.out[0];
            }
        }
    }
    seen.truncate(base);
}

/// Компилирует граф Blueprint в быстрый Lua-скрипт: от каждого события идёт по белым exec-проводам.
pub fn compile(blocks: &[Block]) -> String {
    if blocks.is_empty() {
        return String::new();
    }
    let g = migrate(blocks);
    let mut out = String::new();
    // старые проекты: «При нажатии» + «При отпускании» на одном объекте — это пара нажал/отпустил (эффект кнопки),
    // а не «тап после отпускания», поэтому «При нажатии» срабатывает при касании
    let press_release_pair = g.iter().any(|b| b.kind == BlockKind::OnRelease)
        && g.iter().any(|b| b.kind == BlockKind::OnTap);
    for ev in g.iter().filter(|b| b.kind.is_event()) {
        let (head, foot, ind): (String, &str, usize) = match ev.kind {
            BlockKind::OnStart => (String::new(), "", 0),
            BlockKind::OnProcess => ("function _process(dt)\n".into(), "end\n", 1),
            BlockKind::OnTap if press_release_pair => {
                (touch_head(&ev.target, "onBegan", "ev"), "end\n", 1)
            }
            BlockKind::OnTap => (touch_head(&ev.target, "onTap", ""), "end\n", 1),
            BlockKind::OnRelease => (touch_head(&ev.target, "onRelease", "x, y"), "end\n", 1),
            BlockKind::OnPress => (touch_head(&ev.target, "onBegan", "ev"), "end\n", 1),
            BlockKind::OnTouchMove => ("function onTouchMove(x, y, dx, dy)\n".into(), "end\n", 1),
            // в теле доступны `value` (новое значение / первый аргумент сигнала) и `old` (прежнее / второй аргумент)
            BlockKind::OnVarChanged => (
                format!("watch({}, function(value, old)\n", lua_name(&ev.a)),
                "end)\n",
                1,
            ),
            BlockKind::OnPropChanged => (
                format!(
                    "{}:watch({}, function(value, old)\n",
                    lua_target(&ev.target),
                    lua_name(&ev.a)
                ),
                "end)\n",
                1,
            ),
            BlockKind::OnSignal => (
                format!(
                    "{}:connect({}, function(value, old)\n",
                    lua_target(&ev.target),
                    lua_name(&ev.a)
                ),
                "end)\n",
                1,
            ),
            _ => continue,
        };
        out += &head;
        let mut seen = vec![ev.id];
        let mut hw = false;
        emit_chain(&g, ev.out[0], ind, &mut out, &mut seen, &mut hw);
        out += foot;
    }
    // состояние Do Once / FlipFlop — локальное для этого скрипта
    let state: String = g
        .iter()
        .filter_map(|b| match b.kind {
            BlockKind::DoOnce => Some(format!("local _pn_once{}\n", b.id)),
            BlockKind::FlipFlop => Some(format!("local _pn_flip{}\n", b.id)),
            _ => None,
        })
        .collect();
    state + &out
}

pub fn parse_block_exports(blocks: &[Block]) -> Vec<crate::lua::pp::ExportVar> {
    use crate::lua::pp::{ExportType, ExportVar};
    let mut out: Vec<ExportVar> = Vec::new();
    for b in blocks {
        if b.kind != BlockKind::ExportVar {
            continue;
        }
        let name = b.a.trim();
        if name.is_empty() {
            continue;
        }
        let ty = match b.b.trim().to_ascii_lowercase().as_str() {
            "float" | "f32" | "f64" | "number" => ExportType::Float,
            "int" | "i32" | "i64" | "integer" => ExportType::Int,
            "bool" | "boolean" => ExportType::Bool,
            "string" | "str" => ExportType::Str,
            _ => ExportType::Auto,
        };
        let default = b.c.trim().to_string();
        if let Some(ex) = out.iter_mut().find(|v| v.name == name) {
            ex.ty = ty;
            ex.default = default;
        } else {
            out.push(ExportVar {
                name: name.to_string(),
                ty,
                default,
            });
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct BlockDoc {
    pub summary: &'static str,
    pub pins: &'static str,
    pub example: &'static str,
}

impl BlockKind {
    pub fn doc(self) -> BlockDoc {
        use BlockKind as K;
        match self {
            // События
            K::OnStart => BlockDoc {
                summary: "Запускается один раз при входе на сцену или появлении объекта.",
                pins: "Выход: белая стрелка запуска цепочки действий.",
                example: "При старте → Задать переменную score = 0.",
            },
            K::OnProcess => BlockDoc {
                summary: "Выполняется каждый кадр игры (30–120 раз в секунду). Внутри доступна переменная dt (время кадра в секундах).",
                pins: "Выход: белая стрелка, вызываемая каждый кадр.",
                example: "Каждый кадр → Сдвинуть dX = =200 * dt, dY = 0.",
            },
            K::OnTap => BlockDoc {
                summary: "Срабатывает после короткого тапа (палец коснулся и отпустил на месте) по этому объекту. Для эффекта «пока держу» используйте «При нажатии (палец вниз)».",
                pins: "Выход: цепочка действий при клике.",
                example: "При нажатии → Звук hit.wav → Изменить переменную score на 1.",
            },
            K::OnPress => BlockDoc {
                summary: "Срабатывает в момент, когда палец коснулся объекта (ещё до отпускания). Подходит для эффекта нажатия кнопки: уменьшить масштаб при касании, вернуть при отпускании.",
                pins: "Поле: Объект (чьё касание ловить; self — этот). Выход: цепочка действий при касании.",
                example: "При нажатии (палец вниз) → Задать свойство scale = 0.9; При отпускании → scale = 1.",
            },
            K::OnRelease => BlockDoc {
                summary: "Срабатывает в момент отпускания пальца от объекта. Доступны координаты x, y.",
                pins: "Выход: цепочка при отпускании.",
                example: "При отпускании → Задать цвет #4c8df6.",
            },
            K::OnTouchMove => BlockDoc {
                summary: "Срабатывает при ведении пальцем по объекту. Выдаёт координаты x, y и сдвиг dx, dy.",
                pins: "Параметры: x, y, dx, dy.",
                example: "При движении по объекту → Сдвинуть dX = =dx, dY = =dy.",
            },
            K::OnVarChanged => BlockDoc {
                summary: "Срабатывает автоматически каждый раз, когда указанная переменная меняет значение. Доступны value и old.",
                pins: "Поле: Переменная. Параметры: value, old.",
                example: "Когда переменная меняется (score) → Задать текст =Счёт: .. score.",
            },
            K::OnPropChanged => BlockDoc {
                summary: "Срабатывает при изменении свойства выбранного объекта (например x, value, visible). Доступны value и old.",
                pins: "Поля: Объект, Свойство. Параметры: value, old.",
                example: "Когда свойство меняется (hp_bar, value) → Проверить условие.",
            },
            K::OnSignal => BlockDoc {
                summary: "Слушает пользовательский или встроенный сигнал от объекта или шины events.",
                pins: "Поля: Объект, Сигнал. Параметры: value, old.",
                example: "Когда пришёл сигнал (events, game_over) → Перейти на ноду menu.",
            },
            // Управление потоком
            K::Sequence => BlockDoc {
                summary: "Разделяет один входящий сигнал на сколько угодно последовательных выходов (Выход 1, Выход 2, Выход 3…). Кнопки «+ Выход» и «−» на узле добавляют и убирают выходы.",
                pins: "Вход: exec. Выходы: Выход 1 .. Выход N (выполняются по очереди сверху вниз).",
                example: "При старте → Разделить сигнал → Выход 1: звук, Выход 2: частицы, Выход 3: +1 очко.",
            },
            K::If | K::Branch => BlockDoc {
                summary: "Проверяет условие и направляет сигнал в «Да» (если истина) или в «Нет» (если ложь), а затем продолжает ветку «Дальше».",
                pins: "Вход: Условие (текст или провод данных). Выходы: Да, Нет, Дальше.",
                example: "Если условие ({hp} <= 0) → Да: Перейти на ноду game_over.",
            },
            K::IfFloor => BlockDoc {
                summary: "Проверяет, стоит ли объект с физикой/столкновениями на твёрдом полу (on_floor).",
                pins: "Поле: Объект. Выходы: Да, Нет, Дальше.",
                example: "Если на полу (player) → Да: разрешить прыжок.",
            },
            K::FlipFlop => BlockDoc {
                summary: "Переключатель состояний: при первом сигнале идёт в выход A, при втором — в B, при третьем — снова в A и так по очереди.",
                pins: "Вход: exec. Выходы: A (нечётные вызовы), B (чётные вызовы).",
                example: "При нажатии кнопки паузы → FlipFlop → A: открыть меню паузы, B: закрыть меню.",
            },
            K::DoOnce => BlockDoc {
                summary: "Пропускает сигнал только один раз за всё время работы сцены; все последующие сигналы игнорируются.",
                pins: "Вход: exec. Выход: сработает только при первом проходе.",
                example: "Каждый кадр → Если {score} >= 100 → Один раз → Выдать награду.",
            },
            K::RandomSwitch => BlockDoc {
                summary: "Случайным образом (50% / 50%) отправляет сигнал либо в выход 1, либо в выход 2.",
                pins: "Вход: exec. Выходы: 1, 2.",
                example: "При нажатии → Случайный выход → 1: звук монеты, 2: звук бонуса.",
            },
            K::Repeat => BlockDoc {
                summary: "Повторяет ветку «Тело» заданное количество раз, после чего запускает ветку «Готово».",
                pins: "Поле: Раз (число или провод). Выходы: Тело, Готово.",
                example: "Повторить 5 раз → Тело: Клонировать врага → Готово: Лог «Волна создана».",
            },
            K::While => BlockDoc {
                summary: "Выполняет ветку «Тело» в цикле, пока условие остаётся истинным; после завершения идёт в «Готово».",
                pins: "Поле: Условие. Выходы: Тело, Готово.",
                example: "Пока ({timer} > 0) → Тело: Ждать 1 сек → Изменить timer на -1.",
            },
            K::Forever => BlockDoc {
                summary: "Бесконечный цикл: повторяет ветку «Тело» до выхода со сцены (если внутри нет «Ждать», автоматически ждёт 1 кадр).",
                pins: "Вход: exec. Выход: Тело.",
                example: "При старте → Повторять всегда → Ждать 2 сек → Создать врага.",
            },
            K::Wait => BlockDoc {
                summary: "Приостанавливает выполнение текущей цепочки блоков на заданное число секунд, не замораживая остальную игру.",
                pins: "Поле: Секунд (число или провод данных).",
                example: "Показать надпись → Ждать 1.5 сек → Скрыть надпись.",
            },
            K::LoadRes => BlockDoc {
                summary: "Асинхронно предзагружает все картинки проекта и записывает прогресс (0..100) в указанную переменную (удобно для экрана загрузки).",
                pins: "Поле: Перем. % (имя переменной прогресса).",
                example: "Загрузить картинки (load_pct) → Перейти на ноду main_menu.",
            },
            K::Log => BlockDoc {
                summary: "Выводит текст или значение провода данных в окно «Консоль» для отладки.",
                pins: "Поле: Текст (или провод данных).",
                example: "Лог: =\"HP = \" .. tostring(hp).",
            },
            // Объект, текст, тень
            K::SetPos => BlockDoc {
                summary: "Мгновенно перемещает объект в координаты X, Y на сцене.",
                pins: "Поля: Объект, X, Y.",
                example: "Позиция (player, 200, 350).",
            },
            K::MoveBy => BlockDoc {
                summary: "Сдвигает объект относительно текущей позиции на dX по горизонтали и dY по вертикали.",
                pins: "Поля: Объект, dX, dY.",
                example: "Сдвинуть (bullet, 10, 0).",
            },
            K::MoveSlide => BlockDoc {
                summary: "Двигает объект на dX, dY с учётом твёрдых препятствий (solid = true) и обновляет флаги on_floor / on_wall.",
                pins: "Поля: Объект, dX, dY.",
                example: "Двигать со столкн. (player, =vx * dt, =vy * dt).",
            },
            K::SetSize => BlockDoc {
                summary: "Изменяет ширину (Ш) и высоту (В) объекта в пикселях сцены.",
                pins: "Поля: Объект, Ширина, Высота.",
                example: "Размер (box, 180, 90).",
            },
            K::SetText => BlockDoc {
                summary: "Меняет надпись у текстового элемента или кнопки. Поддерживает подстановку {переменная} и теги стиля.",
                pins: "Поля: Объект, Текст.",
                example: "Задать текст (score_lbl, \"Очки: {score}\").",
            },
            K::SetFontSize => BlockDoc {
                summary: "Устанавливает размер шрифта текстового элемента или кнопки.",
                pins: "Поля: Объект, Размер.",
                example: "Размер текста (title, 32).",
            },
            K::SetColor => BlockDoc {
                summary: "Меняет цвет заливки фигуры или цвет текста (формат #RGB, #RRGGBB или #RRGGBBAA).",
                pins: "Поля: Объект, Цвет.",
                example: "Задать цвет (btn, #2fb872).",
            },
            K::SetVisible => BlockDoc {
                summary: "Показывает (true) или скрывает (false) объект на сцене.",
                pins: "Поля: Объект, Виден (true/false).",
                example: "Видимость (pause_panel, true).",
            },
            K::SetRadius => BlockDoc {
                summary: "Задаёт скругление углов прямоугольника или кнопки.",
                pins: "Поля: Объект, Радиус.",
                example: "Скругление углов (card, 16).",
            },
            K::SetStroke => BlockDoc {
                summary: "Настраивает толщину и цвет обводки текста.",
                pins: "Поля: Объект, Размер, Цвет.",
                example: "Обводка текста (score_lbl, 3, #000000).",
            },
            K::SetShadow => BlockDoc {
                summary: "Настраивает размытие и цвет тени объекта.",
                pins: "Поля: Объект, Размер, Цвет.",
                example: "Тень объекта (hero, 12, #000000).",
            },
            K::SetFlip => BlockDoc {
                summary: "Отражает картинку/спрайт объекта по горизонтали (true — влево, false — вправо).",
                pins: "Поля: Объект, Зеркало (true/false).",
                example: "Отразить (player, true).",
            },
            K::SetBar => BlockDoc {
                summary: "Обновляет текущее значение и максимум шкалы прогресса (Bar, например полоски здоровья).",
                pins: "Поля: Объект, Значение, Максимум.",
                example: "Задать шкалу (hp_bar, =hp, 100).",
            },
            K::SetTexture => BlockDoc {
                summary: "Меняет изображение (спрайт) объекта. Поддерживает шаблоны вроде res/images/skin_{id}.png.",
                pins: "Поля: Объект, Путь.",
                example: "Сменить текстуру (hero, res/images/hero_run.png).",
            },
            K::SetProp => BlockDoc {
                summary: "Записывает значение в любое встроенное или пользовательское свойство объекта.",
                pins: "Поля: Объект, Свойство, Значение.",
                example: "Задать свойство (door, locked, false).",
            },
            K::SetCamera => BlockDoc {
                summary: "Привязывает камеру к выбранному объекту и устанавливает масштаб (зум, где 1 = 100%).",
                pins: "Поля: Объект, Зум.",
                example: "Камера следит за (player, 1.2).",
            },
            K::CreateElem => BlockDoc {
                summary: "Создаёт новый элемент на текущей сцене во время игры (rect, circle, text, button, bar).",
                pins: "Поля: Тип, X, Y, Цвет/текст.",
                example: "Создать элемент (circle, 300, 200, #ff5555).",
            },
            K::CloneElem | K::Spawn => BlockDoc {
                summary: "Создаёт копию существующего объекта в координатах X, Y и запускает его скрипты.",
                pins: "Поля: Объект, X, Y.",
                example: "Клонировать объект (enemy_tpl, 500, 240).",
            },
            K::Destroy => BlockDoc {
                summary: "Скрывает и отключает объект со сцены (удаляет из активной игры).",
                pins: "Поле: Объект.",
                example: "Удалить объект (coin).",
            },
            // Переменные и сцена
            K::SetVar => BlockDoc {
                summary: "Записывает новое значение в глобальную или локальную (n_...) переменную.",
                pins: "Поля: Переменная, Значение.",
                example: "Задать переменную (coins, 10).",
            },
            K::AddVar => BlockDoc {
                summary: "Прибавляет число к переменной (отрицательное число уменьшает переменную).",
                pins: "Поля: Переменная, Значение.",
                example: "Изменить переменную (coins, 1).",
            },
            K::GetProp => BlockDoc {
                summary: "Считывает свойство объекта и сохраняет его в переменную.",
                pins: "Поля: Переменная, Объект, Свойство.",
                example: "Переменная = свойство (px, player, x).",
            },
            K::Intercept => BlockDoc {
                summary: "Копирует свойство объекта в переменную ноды и автоматически обновляет её при каждом изменении свойства.",
                pins: "Поля: Объект, Свойство, Переменная.",
                example: "Перехватить значение (slider, value, n_vol).",
            },
            K::ExportVar => BlockDoc {
                summary: "Объявляет параметр экземпляра сцены (@export), который можно настраивать в инспекторе.",
                pins: "Поля: Имя, Тип, По умолч.",
                example: "Экспорт (speed, float, 200.0).",
            },
            K::Bind => BlockDoc {
                summary: "Двусторонне связывает свойство объекта и переменную: изменение одного сразу обновляет другое.",
                pins: "Поля: Объект, Свойство, Переменная.",
                example: "Связать (hp_bar, value, hp).",
            },
            K::Emit => BlockDoc {
                summary: "Отправляет сигнал выбранному объекту или в общую шину events (его поймает блок «Когда пришёл сигнал»).",
                pins: "Поля: Объект, Сигнал, Значение.",
                example: "Отправить сигнал (events, level_win, 1).",
            },
            K::GoNode => BlockDoc {
                summary: "Переключает игру на другую сцену (ноду) с выбранным визуальным переходом (fade, left, right, up, down, none).",
                pins: "Поля: Нода, Эффект.",
                example: "Перейти на ноду (level2, left).",
            },
            K::PlaySound => BlockDoc {
                summary: "Проигрывает короткий звуковой эффект (wav/ogg/mp3) из папки ресурсов проекта.",
                pins: "Поле: Звук (путь к файлу).",
                example: "Звук (sounds/jump.wav).",
            },
            K::PlayMusic => BlockDoc {
                summary: "Запускает фоновую музыку в цикле с указанной громкостью (от 0.0 до 1.0).",
                pins: "Поля: Музыка, Громкость.",
                example: "Музыка (sounds/theme.mp3, 0.7).",
            },
            K::StopMusic => BlockDoc {
                summary: "Останавливает текущую фоновую музыку.",
                pins: "Вход: exec.",
                example: "Стоп музыка.",
            },
            K::CameraShake => BlockDoc {
                summary: "Создаёт эффект тряски камеры с заданной силой (в пикселях) и длительностью (в секундах).",
                pins: "Поля: Сила, Время.",
                example: "Тряска камеры (14, 0.3).",
            },
            K::Particles => BlockDoc {
                summary: "Создаёт всплеск частиц заданного цвета в точке X, Y.",
                pins: "Поля: X, Y, Цвет.",
                example: "Частицы (240, 180, #ffcc33).",
            },
            K::CustomParticles => BlockDoc {
                summary: "Запускает стилизованный эффект частиц (burst, fountain, smoke, snow, square) в точке X, Y.",
                pins: "Поля: Стиль, X, Y, Цвет.",
                example: "Кастомные частицы (fountain, 300, 400, #4c8df6).",
            },
            // Интернет
            K::HttpGet => BlockDoc {
                summary: "Выполняет асинхронный HTTP/HTTPS GET-запрос по URL без зависания игры. Выход «Сразу» идёт мгновенно, а выход «Ответ» срабатывает при получении ответа (текст сохраняется в переменную и в блок «HTTP ответ»).",
                pins: "Поля: URL, В перем. Выходы: Сразу, Ответ.",
                example: "HTTP GET (https://example.com/score.txt, srv_text) → Ответ: Задать текст (lbl, =srv_text).",
            },
            K::HttpPost => BlockDoc {
                summary: "Отправляет асинхронный HTTP/HTTPS POST-запрос с телом (например JSON) на сервер. При получении ответа запускает ветку «Ответ» и сохраняет ответ в переменную.",
                pins: "Поля: URL, Тело, В перем. Выходы: Сразу, Ответ.",
                example: "HTTP POST (https://api.site/send, =payload, res_json) → Ответ: Лог =res_json.",
            },
            K::OpenUrl => BlockDoc {
                summary: "Открывает веб-ссылку во внешнем браузере устройства.",
                pins: "Поле: URL.",
                example: "Открыть ссылку (https://example.com).",
            },
            // Lua
            K::RunLua => BlockDoc {
                summary: "Выполняет произвольный многострочный код на языке Lua прямо внутри цепочки блоков.",
                pins: "Поле: Код (открывает редактор Lua с подсветкой синтаксиса).",
                example: "Выполнить Lua: self.rotation = (self.rotation + 45) % 360.",
            },
            K::LuaCall => BlockDoc {
                summary: "Вызывает любую Lua-функцию по имени (из скрипта или плагина) с аргументами и при необходимости сохраняет результат в переменную.",
                pins: "Поля: Функция, Аргументы, Результат в.",
                example: "Вызвать функцию Lua (calc_damage, 50, 1.5, dmg).",
            },
            K::LuaSetGlobal => BlockDoc {
                summary: "Записывает значение или результат выражения в глобальную переменную Lua для обмена данными между блоками и скриптами.",
                pins: "Поля: Имя Lua, Значение.",
                example: "Lua переменная = значение (difficulty, 2).",
            },
            // Чистые узлы данных
            K::DVar => BlockDoc {
                summary: "Чистый узел данных: возвращает текущее значение переменной для подключения к другим блокам.",
                pins: "Поле: Переменная. Выход: значение.",
                example: "Получить переменную (score) → Сравнить A > 10.",
            },
            K::DProp => BlockDoc {
                summary: "Чистый узел данных: читает свойство объекта (x, y, text, value, visible и др.).",
                pins: "Поля: Объект, Свойство. Выход: значение свойства.",
                example: "Получить свойство (player, x) → Позиция (shadow, X).",
            },
            K::DLit => BlockDoc {
                summary: "Чистый узел данных: хранит фиксированное число, строку или логическое значение (true/false).",
                pins: "Поле: Значение. Выход: константа.",
                example: "Значение (100) → Математика A + B.",
            },
            K::DMath => BlockDoc {
                summary: "Выполняет арифметическую операцию над A и B (+, -, *, /, // целочисленное деление, % остаток, ** степень).",
                pins: "Поля: A, Знак, B. Выход: число.",
                example: "Математика (speed * dt).",
            },
            K::DCompare => BlockDoc {
                summary: "Сравнивает A и B (==, !=, >, <, >=, <=) и поддерживает цепочку дополнительных условий (&&, ||).",
                pins: "Поля: A, Знак, B, Ещё… Выход: true/false.",
                example: "Сравнить (hp > 0) → Если условие.",
            },
            K::DLogic => BlockDoc {
                summary: "Логическое И (and) или ИЛИ (or) для двух условий.",
                pins: "Поля: A, Знак (and/or), B. Выход: true/false.",
                example: "И / ИЛИ (has_key and door_near).",
            },
            K::DNot => BlockDoc {
                summary: "Логическое отрицание (НЕ): превращает true в false, а false в true.",
                pins: "Поле: Значение. Выход: инвертированное true/false.",
                example: "НЕ (is_paused) → Если условие.",
            },
            K::DRand => BlockDoc {
                summary: "Генерирует случайное число в диапазоне от «От» до «До».",
                pins: "Поля: От, До. Выход: случайное число.",
                example: "Случайное число (50, 450) → Позиция X.",
            },
            K::DAbs => BlockDoc {
                summary: "Возвращает модуль числа (убирает знак минус: -5 → 5).",
                pins: "Поле: A. Выход: |A|.",
                example: "Модуль (vx) → Сравнить > 10.",
            },
            K::DMin => BlockDoc {
                summary: "Возвращает меньшее из двух чисел A и B.",
                pins: "Поля: A, B. Выход: min(A, B).",
                example: "Минимум (hp, max_hp).",
            },
            K::DMax => BlockDoc {
                summary: "Возвращает большее из двух чисел A и B.",
                pins: "Поля: A, B. Выход: max(A, B).",
                example: "Максимум (score, 0).",
            },
            K::DClamp => BlockDoc {
                summary: "Ограничивает число в пределах от Мин до Макс.",
                pins: "Поля: Значение, Мин, Макс. Выход: число в диапазоне [Мин, Макс].",
                example: "Ограничить (hp, 0, 100).",
            },
            K::DConcat => BlockDoc {
                summary: "Склеивает два значения (текст и/или числа) в одну строку.",
                pins: "Поля: A, B. Выход: объединённая строка.",
                example: "Склеить текст (\"Уровень \", level) → Задать текст.",
            },
            K::DHttpResp => BlockDoc {
                summary: "Чистый узел данных: возвращает текст ответа последнего завершённого HTTP-запроса (http.last_response).",
                pins: "Выход: строка ответа сервера.",
                example: "HTTP ответ → Задать текст (result_lbl).",
            },
            K::DHttpStatus => BlockDoc {
                summary: "Чистый узел данных: возвращает числовой HTTP-код последнего запроса (например 200, 404 или 0 при ошибке сети).",
                pins: "Выход: число (код статуса).",
                example: "HTTP код статуса == 200 → Если условие.",
            },
            K::DLuaExpr => BlockDoc {
                summary: "Чистый узел данных: вычисляет произвольное Lua-выражение и передаёт результат в провод данных.",
                pins: "Поле: Выражение. Выход: результат выражения.",
                example: "Lua выражение (math.floor(_time)) → Задать текст.",
            },
            K::Else | K::End => BlockDoc {
                summary: "Служебный блок совместимости со старыми проектами.",
                pins: "Нет.",
                example: "",
            },
        }
    }
}
