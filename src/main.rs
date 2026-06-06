use axum::{Router, extract::State, response::Html, routing::get};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::convert::TryInto;
use std::env;
use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

const DEFAULT_NUT_HOST: &str = "192.168.2.1";
const DEFAULT_NUT_PORT: u16 = 3493;
const DEFAULT_NUT_UPS_NAME: &str = "qnapups";
const DEFAULT_NUT_TIMEOUT_SECONDS: u64 = 5;

// 1. DATA LAYOUT
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UpsMetric {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
struct UpsConfig {
    hostname: String,
    port: u16,
    ups_name: String,
    timeout: Duration,
}

impl Default for UpsConfig {
    fn default() -> Self {
        Self {
            hostname: DEFAULT_NUT_HOST.into(),
            port: DEFAULT_NUT_PORT,
            ups_name: DEFAULT_NUT_UPS_NAME.into(),
            timeout: Duration::from_secs(DEFAULT_NUT_TIMEOUT_SECONDS),
        }
    }
}

impl UpsConfig {
    fn from_env() -> Result<Self, String> {
        Self::from_lookup(|key| env::var(key).ok())
    }

    fn from_lookup<F>(mut lookup: F) -> Result<Self, String>
    where
        F: FnMut(&str) -> Option<String>,
    {
        let defaults = Self::default();
        let hostname = non_empty_value(lookup("NUT_HOST"), "NUT_HOST", defaults.hostname)?;
        let ups_name = non_empty_value(lookup("NUT_UPS_NAME"), "NUT_UPS_NAME", defaults.ups_name)?;
        let port = parse_env_value(lookup("NUT_PORT"), "NUT_PORT", defaults.port)?;
        let timeout_seconds = parse_env_value(
            lookup("NUT_TIMEOUT_SECONDS"),
            "NUT_TIMEOUT_SECONDS",
            DEFAULT_NUT_TIMEOUT_SECONDS,
        )?;

        if port == 0 {
            return Err("NUT_PORT must be greater than zero".into());
        }
        if timeout_seconds == 0 {
            return Err("NUT_TIMEOUT_SECONDS must be greater than zero".into());
        }

        Ok(Self {
            hostname,
            port,
            ups_name,
            timeout: Duration::from_secs(timeout_seconds),
        })
    }
}

fn non_empty_value(value: Option<String>, name: &str, default: String) -> Result<String, String> {
    match value {
        Some(value) if value.trim().is_empty() => Err(format!("{name} must not be empty")),
        Some(value) => Ok(value),
        None => Ok(default),
    }
}

fn parse_env_value<T>(value: Option<String>, name: &str, default: T) -> Result<T, String>
where
    T: std::str::FromStr,
{
    value.map_or(Ok(default), |value| {
        value
            .parse()
            .map_err(|_| format!("{name} has an invalid value: {value}"))
    })
}

// 2. LOCAL NUT DAEMON TCP READER
async fn fetch_live_ups_metrics(config: &UpsConfig) -> Result<Vec<UpsMetric>, String> {
    run_with_timeout(config.timeout, fetch_live_ups_metrics_inner(config)).await
}

async fn run_with_timeout<F, T>(timeout: Duration, operation: F) -> Result<T, String>
where
    F: Future<Output = Result<T, String>>,
{
    tokio::time::timeout(timeout, operation)
        .await
        .map_err(|_| format!("NUT request timed out after {timeout:?}"))?
}

async fn fetch_live_ups_metrics_inner(config: &UpsConfig) -> Result<Vec<UpsMetric>, String> {
    // Convert the target address cleanly into a rups-native Host definition layout
    let host_config = (config.hostname.clone(), config.port)
        .try_into()
        .map_err(|e| format!("Invalid NUT host configuration: {e}"))?;

    // Use ConfigBuilder to build the setup parameters natively
    let client_config = rups::ConfigBuilder::new()
        .with_host(host_config)
        .with_timeout(config.timeout)
        .build();

    // Instantiate an asynchronous tokio connection client via Connection::new
    let mut client = rups::tokio::Connection::new(&client_config)
        .await
        .map_err(|e| format!("NUT Connection failed: {e}"))?;

    let vars = client
        .list_vars(&config.ups_name)
        .await
        .map_err(|e| format!("Failed to retrieve variables: {e}"))?;

    let metrics = vars
        .into_iter()
        .map(|var| UpsMetric {
            label: var.name().to_string(),
            value: var.value().to_string(),
        })
        .collect();

    Ok(metrics)
}

// 3. LEPTOS 0.8 VIEW COMPONENT
#[component]
pub fn UpsDashboard(metrics: Vec<UpsMetric>) -> impl IntoView {
    view! {
        <html>
            <head>
                <title>"UPS Telemetry System"</title>
                <meta charset="utf-8"/>
                <style>
                    "body { font-family: system-ui, sans-serif; max-width: 800px; margin: 40px auto; padding: 0 20px; background-color: #f9f9f9; }"
                    "table { width: 100%; border-collapse: collapse; background: white; border-radius: 6px; overflow: hidden; box-shadow: 0 2px 5px rgba(0,0,0,0.05); }"
                    "th, td { padding: 12px 15px; text-align: left; border-bottom: 1px solid #eee; }"
                    "th { background-color: #0070f3; color: white; font-weight: 600; }"
                    "td.value { font-family: monospace; color: #0070f3; font-weight: bold; }"
                    ".btn { display: inline-block; padding: 10px 20px; background: #0070f3; color: white; border: none; border-radius: 4px; font-weight: bold; cursor: pointer; font-size: 14px; text-decoration: none; }"
                    ".btn:hover { background: #0051b3; }"
                </style>
            </head>
            <body>
                <h2>"UPS Local Monitoring Panel"</h2>

                <button onclick="window.location.reload();" class="btn">
                    "Reload Live Metrics"
                </button>

                <hr style="margin: 20px 0; border: 0; border-top: 1px solid #ddd;" />

                <table>
                    <thead>
                        <tr>
                            <th>"Variable Property"</th>
                            <th>"Telemetry Value"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {metrics.into_iter().map(|metric| {
                            view! {
                                <tr>
                                    <td><strong>{metric.label}</strong></td>
                                    <td class="value">{metric.value}</td>
                                </tr>
                            }
                        }).collect::<Vec<_>>()}
                    </tbody>
                </table>
            </body>
        </html>
    }
}

// 4. AXUM REQUEST HANDLER
fn metrics_from_result(result: Result<Vec<UpsMetric>, String>) -> Vec<UpsMetric> {
    match result {
        Ok(data) => data,
        Err(err_msg) => vec![
            UpsMetric {
                label: "CONNECTION_STATUS".into(),
                value: "OFFLINE".into(),
            },
            UpsMetric {
                label: "ERROR_LOG".into(),
                value: err_msg,
            },
        ],
    }
}

fn render_dashboard(metrics: Vec<UpsMetric>) -> String {
    // Render directly to a standard HTML string via .to_html() in Leptos 0.8
    (view! { <UpsDashboard metrics=metrics /> }).to_html()
}

async fn handle_dashboard_request(State(config): State<UpsConfig>) -> Html<String> {
    let ups_data = metrics_from_result(fetch_live_ups_metrics(&config).await);
    Html(render_dashboard(ups_data))
}

fn build_app(config: UpsConfig) -> Router {
    Router::new()
        .route("/", get(handle_dashboard_request))
        .with_state(config)
}

#[tokio::main]
async fn main() {
    let config = UpsConfig::from_env().expect("Invalid NUT configuration");
    let app = build_app(config);

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    println!("🚀 Router proof-of-concept listening at http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode, header},
    };
    use tower::ServiceExt;

    fn metric(label: &str, value: &str) -> UpsMetric {
        UpsMetric {
            label: label.into(),
            value: value.into(),
        }
    }

    #[test]
    fn config_uses_defaults_when_environment_is_empty() {
        let config = UpsConfig::from_lookup(|_| None).unwrap();

        assert_eq!(config, UpsConfig::default());
    }

    #[test]
    fn config_accepts_environment_overrides() {
        let config = UpsConfig::from_lookup(|key| {
            match key {
                "NUT_HOST" => Some("nut.example.test"),
                "NUT_PORT" => Some("4242"),
                "NUT_UPS_NAME" => Some("rack-ups"),
                "NUT_TIMEOUT_SECONDS" => Some("12"),
                _ => None,
            }
            .map(str::to_string)
        })
        .unwrap();

        assert_eq!(
            config,
            UpsConfig {
                hostname: "nut.example.test".into(),
                port: 4242,
                ups_name: "rack-ups".into(),
                timeout: Duration::from_secs(12),
            }
        );
    }

    #[test]
    fn config_rejects_invalid_values() {
        let invalid_port =
            UpsConfig::from_lookup(|key| (key == "NUT_PORT").then(|| "invalid".into()));
        let empty_ups_name =
            UpsConfig::from_lookup(|key| (key == "NUT_UPS_NAME").then(|| " ".into()));
        let zero_timeout =
            UpsConfig::from_lookup(|key| (key == "NUT_TIMEOUT_SECONDS").then(|| "0".into()));

        assert_eq!(
            invalid_port,
            Err("NUT_PORT has an invalid value: invalid".into())
        );
        assert_eq!(empty_ups_name, Err("NUT_UPS_NAME must not be empty".into()));
        assert_eq!(
            zero_timeout,
            Err("NUT_TIMEOUT_SECONDS must be greater than zero".into())
        );
    }

    #[tokio::test]
    async fn timeout_returns_an_error_for_a_stalled_operation() {
        let result = run_with_timeout(Duration::from_millis(10), async {
            std::future::pending::<Result<(), String>>().await
        })
        .await;

        assert_eq!(result, Err("NUT request timed out after 10ms".to_string()));
    }

    #[tokio::test]
    async fn timeout_preserves_a_completed_result() {
        let expected = vec![metric("ups.status", "OL")];

        let result = run_with_timeout(Duration::from_secs(1), async {
            Ok::<_, String>(expected.clone())
        })
        .await;

        assert_eq!(result, Ok(expected));
    }

    #[tokio::test]
    async fn dashboard_route_returns_offline_page_after_nut_timeout() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let stalled_server = tokio::spawn(async move {
            let (_stream, _) = listener.accept().await.unwrap();
            std::future::pending::<()>().await;
        });
        let app = build_app(UpsConfig {
            hostname: "127.0.0.1".into(),
            port,
            ups_name: "test-ups".into(),
            timeout: Duration::from_millis(20),
        });

        let response = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();

        stalled_server.abort();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/html; charset=utf-8"
        );

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains("<strong>CONNECTION_STATUS</strong>"));
        assert!(html.contains(r#"<td class="value">OFFLINE</td>"#));
        assert!(html.contains("NUT request timed out after 20ms"));
    }

    #[test]
    fn successful_result_preserves_metrics() {
        let expected = vec![metric("battery.charge", "97"), metric("ups.status", "OL")];

        let actual = metrics_from_result(Ok(expected.clone()));

        assert_eq!(actual, expected);
    }

    #[test]
    fn failed_result_produces_offline_metrics() {
        let metrics = metrics_from_result(Err("connection refused".into()));

        assert_eq!(
            metrics,
            vec![
                metric("CONNECTION_STATUS", "OFFLINE"),
                metric("ERROR_LOG", "connection refused"),
            ]
        );
    }

    #[test]
    fn dashboard_renders_metric_rows() {
        let html = render_dashboard(vec![
            metric("battery.charge", "97"),
            metric("ups.status", "OL"),
        ]);

        assert!(html.contains("UPS Local Monitoring Panel"));
        assert!(html.contains("<strong>battery.charge</strong>"));
        assert!(html.contains(r#"<td class="value">97</td>"#));
        assert!(html.contains("<strong>ups.status</strong>"));
        assert!(html.contains(r#"<td class="value">OL</td>"#));
    }

    #[test]
    fn dashboard_escapes_untrusted_metric_content() {
        let html = render_dashboard(vec![metric(
            r#"<script>alert("label")</script>"#,
            r#"<script>alert("value")</script>"#,
        )]);

        assert!(!html.contains("<script>"));
        assert!(html.contains(r#"&lt;script&gt;alert("label")&lt;/script&gt;"#));
        assert!(html.contains(r#"&lt;script&gt;alert("value")&lt;/script&gt;"#));
    }

    #[test]
    fn offline_result_renders_status_and_error() {
        let metrics = metrics_from_result(Err("NUT unavailable".into()));
        let html = render_dashboard(metrics);

        assert!(html.contains("<strong>CONNECTION_STATUS</strong>"));
        assert!(html.contains(r#"<td class="value">OFFLINE</td>"#));
        assert!(html.contains("<strong>ERROR_LOG</strong>"));
        assert!(html.contains(r#"<td class="value">NUT unavailable</td>"#));
    }
}
