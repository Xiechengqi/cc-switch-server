use super::FetchedProviderModel;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    models: Vec<Value>,
    next_page_token: Option<String>,
}

pub(super) fn parse_page(
    raw: Value,
) -> Result<(Vec<FetchedProviderModel>, Option<String>), &'static str> {
    let page: Page = serde_json::from_value(raw).map_err(|_| "invalid models page")?;
    Ok((
        page.models
            .into_iter()
            .map(parse_row)
            .collect::<Result<_, _>>()?,
        page.next_page_token.filter(|s| !s.is_empty()),
    ))
}

pub(in crate::api) fn declared_methods(raw: &Value) -> BTreeSet<&str> {
    raw["supportedGenerationMethods"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .collect()
}

fn parse_row(raw: Value) -> Result<FetchedProviderModel, &'static str> {
    let upstream = raw
        .get("name")
        .or_else(|| raw.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .ok_or("missing model name")?;
    let id = crate::domain::providers::gemini_ingress::native_model_id(upstream)
        .ok_or("invalid model name")?;
    if let Some(methods) = raw.get("supportedGenerationMethods") {
        if !methods.as_array().is_some_and(|items| {
            items
                .iter()
                .all(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
        }) {
            return Err("invalid supportedGenerationMethods");
        }
    }
    Ok(FetchedProviderModel {
        id: id.to_owned(),
        upstream_model: upstream.to_owned(),
        display_name: raw
            .get("displayName")
            .and_then(Value::as_str)
            .map(str::to_owned),
        raw,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::providers::{
        http_catalog::{self, CatalogWire},
        PROVIDER_MODELS_RESPONSE_BODY_LIMIT_BYTES,
    };
    use axum::{extract::Query, routing::get, Json, Router};
    use reqwest::{header::HeaderMap, Client};
    use serde_json::json;
    use std::{collections::BTreeMap, time::Duration};

    async fn fixture_page(
        mode: &str,
        params: BTreeMap<String, String>,
    ) -> (axum::http::StatusCode, Json<Value>) {
        use axum::http::StatusCode;
        if mode == "deadline" {
            // Each page fits individually, but their combined duration exceeds the operation budget.
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        if mode == "empty" {
            return (StatusCode::OK, Json(json!({"models":[]})));
        }
        let Some(token) = params.get("pageToken") else {
            return (
                StatusCode::OK,
                Json(json!({"models":[{"name":"first"}],"nextPageToken":"1"})),
            );
        };
        let payload = match mode {
            "error" => json!({"models":[],"error":{"message":"bad"}}),
            "foreign-cursor" => json!({"models":[],"has_more":true,"last_id":"next"}),
            "missing" => json!({}),
            "bad-row" => json!({"models":[{}]}),
            "methods" => json!({"models":[{"name":"m","supportedGenerationMethods":"oops"}]}),
            "conflict" => {
                json!({"models":[{"name":"models/first","supportedGenerationMethods":["embedContent"]}]})
            }
            "repeated" => json!({"models":[],"nextPageToken":"1"}),
            "many" => {
                json!({"models":[],"nextPageToken":(token.parse::<usize>().unwrap()+1).to_string()})
            }
            "deadline" => json!({"models":[]}),
            "second" => return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({}))),
            "size" => {
                json!({"models":[],"padding":"a".repeat(PROVIDER_MODELS_RESPONSE_BODY_LIMIT_BYTES - 40)})
            }
            _ => unreachable!(),
        };
        (StatusCode::OK, Json(payload))
    }

    #[tokio::test]
    async fn incomplete_pages_never_publish_a_partial_or_successful_empty_catalog() {
        for (mode, reason) in [
            ("empty", None),
            ("error", Some("error object")),
            ("foreign-cursor", Some("unsupported continuation")),
            ("missing", Some("invalid models page")),
            ("bad-row", Some("missing model name")),
            ("methods", Some("invalid supportedGenerationMethods")),
            ("conflict", Some("conflicting methods")),
            ("repeated", Some("repeated")),
            ("many", Some("page limit")),
            ("deadline", Some("deadline")),
            ("second", Some("503")),
            ("size", Some("byte limit")),
        ] {
            let router = Router::new().route(
                "/models",
                get(move |Query(params): Query<BTreeMap<String, String>>| {
                    fixture_page(mode, params)
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/models", listener.local_addr().unwrap());
            let upstream = tokio::spawn(async move {
                axum::serve(listener, router).await.unwrap();
            });
            let timeout = if mode == "deadline" {
                Duration::from_millis(240)
            } else {
                Duration::from_secs(10)
            };
            let result = http_catalog::fetch(
                &Client::new(),
                url,
                HeaderMap::new(),
                timeout,
                CatalogWire::Gemini,
            )
            .await;
            match reason {
                Some(reason) => {
                    let error = result.unwrap_err();
                    assert!(error.message.contains(reason), "{mode}: {}", error.message);
                }
                None => assert!(result.unwrap().models.is_empty()),
            }
            upstream.abort();
        }
    }
}
