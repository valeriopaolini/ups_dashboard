use axum::{Router, response::Html, routing::get};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::convert::TryInto;
use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

const NUT_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

// 1. DATA LAYOUT
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UpsMetric {
    pub label: String,
    pub value: String,
}

// 2. LOCAL NUT DAEMON TCP READER
async fn fetch_live_ups_metrics() -> Result<Vec<UpsMetric>, String> {
    run_with_timeout(NUT_REQUEST_TIMEOUT, fetch_live_ups_metrics_inner()).await
}

async fn run_with_timeout<F, T>(timeout: Duration, operation: F) -> Result<T, String>
where
    F: Future<Output = Result<T, String>>,
{
    tokio::time::timeout(timeout, operation)
        .await
        .map_err(|_| format!("NUT request timed out after {timeout:?}"))?
}

async fn fetch_live_ups_metrics_inner() -> Result<Vec<UpsMetric>, String> {
    let hostname = "192.168.2.1".to_string();
    let port = 3493;

    // Convert the target address cleanly into a rups-native Host definition layout
    let host_config = (hostname, port).try_into().unwrap_or_default();

    // Use ConfigBuilder to build the setup parameters natively
    let config = rups::ConfigBuilder::new()
        .with_host(host_config)
        .with_timeout(NUT_REQUEST_TIMEOUT)
        .build();

    // Instantiate an asynchronous tokio connection client via Connection::new
    let mut client = rups::tokio::Connection::new(&config)
        .await
        .map_err(|e| format!("NUT Connection failed: {e}"))?;

    // Query your target UPS system by its configuration name (e.g. "qnapups" or "ups")
    let vars = client
        .list_vars("qnapups")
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

async fn handle_dashboard_request() -> Html<String> {
    let ups_data = metrics_from_result(fetch_live_ups_metrics().await);
    Html(render_dashboard(ups_data))
}

#[tokio::main]
async fn main() {
    let app = Router::new().route("/", get(handle_dashboard_request));

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    println!("🚀 Router proof-of-concept listening at http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metric(label: &str, value: &str) -> UpsMetric {
        UpsMetric {
            label: label.into(),
            value: value.into(),
        }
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
