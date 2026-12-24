//! The console and desktop render the same evidence. Neither parses the other's text.
use super::burst::format_bytes;
use std::fmt::{self, Display, Formatter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Model { reason: String, model: String },
    Created { pid:u32, paths:usize, created:usize, received:Option<u64> },
    Writes {
        pid: u32,
        paths: usize,
        received: Option<u64>,
    },
    Minute {
        bytes: u64,
        limit: u64,
    },
    Daily {
        bytes: u64,
        limit: u64,
    },
    Sensitive {
        pid: u32,
        cross: bool,
        target: String,
        targets: usize,
    },
    NewNames {
        count: usize,
    },
    MonitorError(String),
    Summary { count: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub source: String,
    pub kind: Kind,
}
impl Event {
    pub fn new(source: impl Into<String>, kind: Kind) -> Self {
        Self {
            source: source.into(),
            kind,
        }
    }
    pub fn traffic(&self) -> bool {
        matches!(self.kind, Kind::Daily { .. } | Kind::Minute { .. })
    }
    pub fn tag(&self) -> &'static str {
        match &self.kind {
            Kind::Model { .. } => "模型复核",
            Kind::Created { .. } => "新建与写入",
            Kind::Writes { .. } => "批量写入",
            Kind::Minute { .. } => "大量接收",
            Kind::Daily { .. } => "当日流量超限",
            Kind::Sensitive { cross: true, .. } => "跨工具读取",
            Kind::Sensitive { .. } => "敏感路径访问",
            Kind::NewNames { .. } => "批量新增",
            Kind::Summary { .. } => "提醒汇总",
            Kind::MonitorError(_) => "监测异常",
        }
    }
    pub fn lines(&self) -> (String, String) {
        match &self.kind {
            Kind::Model { reason, model } => (reason.clone(),format!("请求 {model} · 请核对原报告")),
            Kind::Created {pid,paths,created,received} => (
                format!("60 秒内 {paths} 个路径 · 新建 {created} 个"),
                format!("PID {pid} · {}", rx(*received)),
            ),
            Kind::Writes {
                pid,
                paths,
                received,
            } => (
                format!("60 秒内写入 {paths} 个不同路径"),
                format!("PID {pid} · {}", rx(*received)),
            ),
            Kind::Minute { bytes, limit } => (
                format!("60 秒已测接收 {}", format_bytes(*bytes)),
                format!("工具合计 · 阈值 {limit} MB"),
            ),
            Kind::Daily { bytes, limit } => (
                format!("当日已测接收 {}", format_bytes(*bytes)),
                format!("工具合计 · 阈值 {limit} MB"),
            ),
            Kind::Sensitive {
                pid,
                target,
                targets,
                ..
            } => (
                target.clone(),
                format!("PID {pid} · 4663{}", count_text(*targets)),
            ),
            Kind::NewNames { count } => (
                format!("60 秒内新增 {count} 个不同文件名"),
                "来源程序未知".into(),
            ),
            Kind::Summary { count } => (
                format!("另有 {count} 条提醒未单独显示"),
                "请查看控制台记录".into(),
            ),
            Kind::MonitorError(detail) => (detail.clone(), "请查看控制台".into()),
        }
    }
}
fn rx(value: Option<u64>) -> String {
    value
        .map(|n| format!("已测接收 {}", format_bytes(n)))
        .unwrap_or_else(|| "接收量未知".into())
}
fn count_text(n: usize) -> String {
    if n > 1 {
        format!(" · 累计 {n} 个目标")
    } else {
        String::new()
    }
}
impl Display for Event {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} · ", self.source)?;
        match &self.kind {
            Kind::Model { reason,model } => write!(f,"模型复核 · {reason} · 请求 {model}"),
            Kind::Created {pid,paths,created,received} => write!(f,
                "新建与写入 · PID {pid} · 60 秒内 {paths} 个不同路径 · 新建 {created} 个 · {}", rx(*received)),
            Kind::Writes {
                pid,
                paths,
                received,
            } => write!(
                f,
                "批量写入 · PID {pid} · 60 秒内记录到 {paths} 个不同写入路径 · {}",
                rx(*received)
            ),
            Kind::Minute { bytes, limit } => write!(
                f,
                "大量接收 · 60 秒内已测接收 {} · 超过 {limit} MB",
                format_bytes(*bytes)
            ),
            Kind::Daily { bytes, limit } => {
                write!(f, "当日已测接收 {} · 超过 {limit} MB", format_bytes(*bytes))
            }
            Kind::Sensitive {
                pid,
                target,
                targets,
                ..
            } => write!(
                f,
                "{} · {target} · PID {pid}{}",
                self.tag(),
                count_text(*targets)
            ),
            Kind::NewNames { count } => {
                write!(f, "60 秒内新增 {count} 个不同文件名 · 来源程序未知")
            }
            Kind::Summary { count } => write!(f, "另有 {count} 条提醒，请查看控制台"),
            Kind::MonitorError(detail) => write!(f, "{detail}"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_and_content_have_one_source() {
        let e = Event::new(
            "A · B",
            Kind::Writes {
                pid: 234,
                paths: 31,
                received: Some(1),
            },
        );
        assert!(!e.traffic());
        assert_eq!(e.tag(), "批量写入");
        assert_eq!(e.lines().1, "PID 234 · 已测接收 1 B");
        assert!(e.to_string().ends_with("已测接收 1 B"));
        let e = Event::new(
            "A",
            Kind::Minute {
                bytes: 200_000_001,
                limit: 200,
            },
        );
        assert!(e.traffic() && e.lines().0.contains("200.000001 MB"));
        let e = Event::new(
            "A",
            Kind::Sensitive {
                pid: 29,
                cross: true,
                target: "配置".into(),
                targets: 2,
            },
        );
        assert_eq!(e.lines().1, "PID 29 · 4663 · 累计 2 个目标");
    }
}
