use super::{
    gemini_catalog, read_provider_control_response_body, ApiError, FetchedProviderModel,
    ProviderModelsFetchResult, PROVIDER_MODELS_RESPONSE_BODY_LIMIT_BYTES,
};
use reqwest::{header::HeaderMap, Client};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq)]
pub(in crate::api) enum CatalogWire {
    Gemini,
    Messages,
    OpenAi,
    Compatible,
}

impl CatalogWire {
    fn cursor(self) -> &'static str {
        match self {
            Self::Gemini => "pageToken",
            Self::Messages => "after_id",
            Self::OpenAi | Self::Compatible => "after",
        }
    }

    fn page(
        self,
        mut raw: Value,
    ) -> Result<(Vec<FetchedProviderModel>, Option<String>), &'static str> {
        if !raw["error"].is_null()
            || raw["type"] == "error"
            || raw["object"] == "error"
            || raw["success"] == false
        {
            return Err("upstream returned an error object");
        }
        let continued = |key: &str| {
            raw.get(key).is_some_and(|v| {
                !v.is_null() && v.as_str() != Some("") && v.as_bool() != Some(false)
            })
        };
        if [
            "next_page_token",
            "next_cursor",
            "nextCursor",
            "next",
            "next_page",
            "hasMore",
        ]
        .iter()
        .any(|key| continued(key))
            || (self == Self::Gemini && continued("has_more"))
            || (self != Self::Gemini && continued("nextPageToken"))
        {
            return Err("unsupported continuation in model catalog");
        }
        if self == Self::Gemini {
            return gemini_catalog::parse_page(raw);
        }
        let next = match raw.get("has_more") {
            None | Some(Value::Bool(false)) => None,
            Some(Value::Bool(true)) => Some(
                raw["last_id"]
                    .as_str()
                    .filter(|v| !v.trim().is_empty())
                    .ok_or("missing model catalog cursor")?
                    .to_owned(),
            ),
            _ => return Err("invalid has_more"),
        };
        let legacy = self == Self::Compatible && raw.get("data").is_none();
        let rows = raw
            .get_mut(if legacy { "models" } else { "data" })
            .and_then(Value::as_array_mut)
            .ok_or("missing model array")?;
        let mut models = Vec::with_capacity(rows.len());
        for row in rows {
            let key = row.get("id").or_else(|| {
                if self == Self::Compatible {
                    row.get("name")
                } else {
                    None
                }
            });
            let name = key
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("missing model id")?;
            let id = if legacy {
                name.strip_prefix("models/").unwrap_or(name)
            } else {
                name
            };
            if id.is_empty() {
                return Err("empty model id");
            }
            models.push(FetchedProviderModel {
                id: id.to_owned(),
                upstream_model: name.to_owned(),
                display_name: row
                    .get("displayName")
                    .or_else(|| row.get("display_name"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                raw: row.take(),
            });
        }
        Ok((models, next))
    }
}

pub(in crate::api) async fn fetch(
    client: &Client,
    url: String,
    headers: HeaderMap,
    timeout: Duration,
    wire: CatalogWire,
) -> Result<ProviderModelsFetchResult, ApiError> {
    let models = tokio::time::timeout(timeout, read_pages(client, &url, &headers, wire))
        .await
        .map_err(|_| {
            ApiError::bad_gateway("incomplete model catalog: discovery deadline exceeded")
        })??;
    Ok(ProviderModelsFetchResult {
        url,
        models,
        source: Some("upstream".into()),
        stale: Some(false),
        fetched_at_ms: Some(chrono::Utc::now().timestamp_millis()),
    })
}

async fn read_pages(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    wire: CatalogWire,
) -> Result<Vec<FetchedProviderModel>, ApiError> {
    let mut models = Vec::<FetchedProviderModel>::new();
    let mut indices = BTreeMap::<String, usize>::new();
    let mut seen = BTreeSet::new();
    let mut next = None::<String>;
    let mut remaining = PROVIDER_MODELS_RESPONSE_BODY_LIMIT_BYTES;
    for page in 1..=16 {
        let incomplete = |why: &str| {
            ApiError::bad_gateway(format!("incomplete model catalog on page {page}: {why}"))
        };
        let mut request = client.get(url).headers(headers.clone());
        if let Some(cursor) = next.take() {
            request = request.query(&[(wire.cursor(), cursor)]);
        }
        let mut response = request
            .send()
            .await
            .map_err(|e| incomplete(&e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(incomplete(&format!(
                "upstream returned HTTP {}",
                response.status()
            )));
        }
        let body = read_provider_control_response_body(&mut response, remaining)
            .await
            .map_err(|_| incomplete("page read failed or cumulative byte limit exceeded"))?;
        remaining -= body.len();
        let raw = serde_json::from_slice(&body).map_err(|_| incomplete("invalid models page"))?;
        let (rows, cursor) = wire.page(raw).map_err(incomplete)?;
        for row in rows {
            if let Some(&index) = indices.get(&row.id) {
                let old = &models[index].raw;
                if wire == CatalogWire::Gemini {
                    if gemini_catalog::declared_methods(old)
                        != gemini_catalog::declared_methods(&row.raw)
                    {
                        return Err(incomplete("duplicate model has conflicting methods"));
                    }
                } else if old != &row.raw {
                    return Err(incomplete("duplicate model has conflicting descriptors"));
                }
            } else {
                indices.insert(row.id.clone(), models.len());
                models.push(row);
            }
        }
        let Some(cursor) = cursor else {
            if wire == CatalogWire::Gemini {
                models.sort_by(|a, b| a.id.cmp(&b.id));
            }
            return Ok(models);
        };
        if cursor.trim().is_empty() || !seen.insert(cursor.clone()) {
            return Err(incomplete("empty or repeated continuation cursor"));
        }
        next = Some(cursor);
    }
    Err(ApiError::bad_gateway(
        "incomplete model catalog: page limit exceeded",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{extract::Query, http::StatusCode, routing::get, Json, Router};
    use serde_json::json;

    #[tokio::test]
    async fn compatible_catalog_reads_to_completion_with_the_protocol_cursor() {
        for wire in [CatalogWire::Messages, CatalogWire::OpenAi] {
            for mode in [
                "complete",
                "bad-second",
                "conflicting-row",
                "repeat",
                "no-cursor",
                "mixed",
                "error",
                "empty",
                "missing",
                "unknown-next",
            ] {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let url = format!("http://{}/models", listener.local_addr().unwrap());
                let handler = move |Query(query): Query<BTreeMap<String, String>>,
                                    headers: HeaderMap| async move {
                    assert_eq!(headers["authorization"], "Bearer fixture");
                    let first = json!({"data": [{"id":"one"}, {"id":"one"}], "has_more":true, "last_id":"opaque +/"});
                    let page = match mode {
                        "bad-second" if !query.is_empty() => {
                            return (StatusCode::BAD_GATEWAY, Json(json!({})))
                        }
                        "conflicting-row" if !query.is_empty() => {
                            json!({"data":[{"id":"one","display_name":"another"}]})
                        }
                        "repeat" => first,
                        "missing" => json!({}),
                        "error" => json!({"data":[],"error":{"type":"error"}}),
                        "mixed" => json!({"data":[{"id":"one"},{}]}),
                        "no-cursor" => json!({"data":[],"has_more":true}),
                        "unknown-next" => json!({"data":[],"next_cursor":"opaque"}),
                        "empty" => json!({"data":[]}),
                        _ if query.is_empty() => first,
                        _ => {
                            assert_eq!(
                                query.get(wire.cursor()).map(String::as_str),
                                Some("opaque +/")
                            );
                            json!({"data":[{"id":"two"}],"has_more":false})
                        }
                    };
                    (StatusCode::OK, Json(page))
                };
                let route = Router::new().route("/models", get(handler));
                let server =
                    tokio::spawn(async move { axum::serve(listener, route).await.unwrap() });
                let mut headers = HeaderMap::new();
                headers.insert("authorization", "Bearer fixture".parse().unwrap());
                let result =
                    fetch(&Client::new(), url, headers, Duration::from_secs(3), wire).await;
                match mode {
                    "complete" => assert_eq!(
                        result
                            .unwrap()
                            .models
                            .iter()
                            .map(|m| m.id.as_str())
                            .collect::<Vec<_>>(),
                        ["one", "two"]
                    ),
                    "empty" => assert!(result.unwrap().models.is_empty()),
                    _ => assert!(result.is_err(), "{mode}"),
                }
                server.abort();
            }
        }
    }
}
