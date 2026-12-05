//! `GET|POST /owner/shops` — the shops an owner manages (multi-shop: FEATURES 3.64),
//! plus the per-shop static pay QR (ถุงเงิน, migration 0016).

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::owner::OwnerAuth;
use crate::extract::ApiJson;
use crate::util::{clean_name, int, now_ms, parse_uuid, txt};
use crate::{db, error::ApiError, monitor, AppState};

#[derive(Debug, Serialize, Deserialize)]
pub struct Shop {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    /// The shop's static Thai QR payload (migration 0016); NULL = none set.
    pub pay_qr_payload: Option<String>,
    /// When that payload was last replaced / cleared (unix ms); NULL = never.
    pub pay_qr_updated_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateShopBody {
    pub id: String,
    pub name: String,
}

/// `PUT /owner/shops/{shop_id}/pay-qr` body: the QR string the owner pasted
/// out of their bank app (validated by [`crate::thaiqr::validate`]).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayQrBody {
    pub payload: String,
}

#[worker::send]
pub async fn list(
    State(state): State<AppState>,
    _owner: OwnerAuth,
) -> Result<Json<Vec<Shop>>, ApiError> {
    let shops = db::db(&state.env)?
        .prepare(
            "SELECT id, name, created_at, pay_qr_payload, pay_qr_updated_at
             FROM shops
             ORDER BY created_at, id",
        )
        .all()
        .await?
        .results::<Shop>()?;
    Ok(Json(shops))
}

/// Create with a client-generated id. Idempotent (offline retries, 3.70):
/// same id + same name replays as `200` with the same body; same id with a
/// different name is a `409`.
#[worker::send]
pub async fn create(
    State(state): State<AppState>,
    _owner: OwnerAuth,
    ApiJson(body): ApiJson<CreateShopBody>,
) -> Result<Response, ApiError> {
    let id = parse_uuid(&body.id, "id")?.to_string();
    let name = clean_name(&body.name)?;
    let now = now_ms();

    let existing = db::db(&state.env)?
        .prepare(
            "SELECT id, name, created_at, pay_qr_payload, pay_qr_updated_at
             FROM shops
             WHERE id = ?1",
        )
        .bind(&[txt(&id)])?
        .first::<Shop>(None)
        .await?;
    if let Some(shop) = existing {
        return if shop.name == name {
            Ok(Json(shop).into_response())
        } else {
            Err(ApiError::Conflict(format!(
                "shop {id} already exists with a different name"
            )))
        };
    }

    let shop = Shop {
        id: id.clone(),
        name: name.clone(),
        created_at: now,
        pay_qr_payload: None,
        pay_qr_updated_at: None,
    };
    db::db(&state.env)?
        .prepare(
            "INSERT INTO shops (id, name, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?3)",
        )
        .bind(&[txt(&id), txt(&name), int(now)])?
        .run()
        .await?;
    Ok((StatusCode::CREATED, Json(shop)).into_response())
}

/// Name of that shop, or 404 when the row does not exist. Shared by both
/// pay-QR handlers: they must refuse (and say "no such shop") before writing.
async fn shop_name(env: &worker::Env, shop_id: &str) -> Result<String, ApiError> {
    db::db(env)?
        .prepare("SELECT name FROM shops WHERE id = ?1")
        .bind(&[txt(shop_id)])?
        .first::<String>(Some("name"))
        .await?
        .ok_or(ApiError::NotFound)
}

/// `PUT /owner/shops/{shop_id}/pay-qr`: set the shop's static Thai QR (the
/// "my QR" string from the owner's bank app, migration 0016). The payload is
/// validated field by field ([`crate::thaiqr::validate`]) — a mistyped paste
/// is a 400, never a QR the POS would render wrongly. The operator is told
/// every change, so a swapped QR (money going to the wrong account) cannot
/// happen silently.
#[worker::send]
pub async fn put_pay_qr(
    State(state): State<AppState>,
    owner: OwnerAuth,
    Path(shop_id): Path<String>,
    ApiJson(body): ApiJson<PayQrBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let shop_id = parse_uuid(&shop_id, "shop_id")?.to_string();
    let payload = body.payload.trim().to_owned();
    let info = crate::thaiqr::validate(&payload)
        .map_err(|msg| ApiError::coded(StatusCode::BAD_REQUEST, "bad_pay_qr", msg))?;
    let name = shop_name(&state.env, &shop_id).await?;
    let now = now_ms();

    db::db(&state.env)?
        .prepare(
            "UPDATE shops
             SET pay_qr_payload = ?1, pay_qr_updated_at = ?2, pay_qr_updated_by = ?3,
                 updated_at = ?2
             WHERE id = ?4",
        )
        .bind(&[txt(&payload), int(now), txt(&owner.email), txt(&shop_id)])?
        .run()
        .await?;

    let account = info.account_name.as_deref().unwrap_or("-");
    monitor::notify(
        &state.env,
        &format!("🟡 rice-pos: ร้าน {name} เปลี่ยน QR รับเงิน (บัญชี {account}) โดย {}", owner.email),
    )
    .await;

    Ok(Json(json!({
        "shop_id": shop_id,
        "pay_qr_payload": payload,
        "account_name": info.account_name,
        "pay_qr_updated_at": now,
    })))
}

/// `DELETE /owner/shops/{shop_id}/pay-qr`: forget the payload (and who set
/// it / when), so the POS stops offering the QR path for this shop. Same
/// operator notification as a replacement.
#[worker::send]
pub async fn delete_pay_qr(
    State(state): State<AppState>,
    owner: OwnerAuth,
    Path(shop_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let shop_id = parse_uuid(&shop_id, "shop_id")?.to_string();
    let name = shop_name(&state.env, &shop_id).await?;

    db::db(&state.env)?
        .prepare(
            "UPDATE shops
             SET pay_qr_payload = NULL, pay_qr_updated_at = NULL, pay_qr_updated_by = NULL,
                 updated_at = ?1
             WHERE id = ?2",
        )
        .bind(&[int(now_ms()), txt(&shop_id)])?
        .run()
        .await?;

    monitor::notify(
        &state.env,
        &format!("🟡 rice-pos: ร้าน {name} ลบ QR รับเงิน โดย {}", owner.email),
    )
    .await;

    Ok(StatusCode::NO_CONTENT)
}
