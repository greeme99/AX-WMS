// AX-WMS 핵심 도메인 불변식(음수재고 차단, 이원화 SKU, FEFO/FIFO, 배터리 SoC 구역 제한, Box/PLT 환산).

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// 제품군별 재고 관리 모드 (Blue Yonder + Manhattan 이원화).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TrackingMode {
    /// 의료기기·배터리 — 개별 S/N + LOT + 유효기간(FEFO) 또는 SoC/Grade
    SerialLot,
    /// 전장부품 — LOT + 릴(Reel) 번호 + FIFO
    LotReel,
    /// 소비재·수처리필터 — 박스/파레트 입수량 환산 + Wave Picking
    BoxPlt,
}

/// 출고 할당 정책.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AllocationRule {
    Fefo,
    Fifo,
}

/// 재고 잔량 스냅샷 및 음수재고 불변식 (`on_hand - allocated - hold = available >= 0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockInvariant {
    pub on_hand: Decimal,
    pub allocated: Decimal,
    pub hold: Decimal,
}

impl StockInvariant {
    pub fn available(&self) -> Decimal {
        self.on_hand - self.allocated - self.hold
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.on_hand < Decimal::ZERO
            || self.allocated < Decimal::ZERO
            || self.hold < Decimal::ZERO
        {
            return Err("stock quantities cannot be negative");
        }
        if self.available() < Decimal::ZERO {
            return Err("available stock cannot be negative");
        }
        Ok(())
    }

    /// 요청 수량 할당 시뮬레이션 — 가용재고 부족 시 즉시 차단한다.
    pub fn try_allocate(&self, qty: Decimal) -> Result<Self, &'static str> {
        if qty <= Decimal::ZERO {
            return Err("allocation quantity must be positive");
        }
        let next = Self {
            allocated: self.allocated + qty,
            ..*self
        };
        next.validate()?;
        Ok(next)
    }
}

/// 배터리 등 위험물 보관 구역 SoC 제한 검증 (Blue Yonder / Nexplant).
pub fn validate_hazmat_putaway(
    item_soc_pct: Option<Decimal>,
    location_max_soc_pct: Option<Decimal>,
) -> Result<(), &'static str> {
    if let (Some(soc), Some(max_soc)) = (item_soc_pct, location_max_soc_pct) {
        if soc > max_soc {
            return Err("battery SoC exceeds location maximum safety limit");
        }
    }
    Ok(())
}

/// 소비재·수처리 필터 박스/파레트 입수량 환산 (기본 EA 단위 기준).
pub fn convert_to_base_qty(qty: Decimal, pack_factor: Decimal) -> Result<Decimal, &'static str> {
    if qty <= Decimal::ZERO || pack_factor <= Decimal::ZERO {
        return Err("quantity and pack factor must be positive");
    }
    Ok(qty * pack_factor)
}

/// 할당 후보 LOT 정보 (FEFO/FIFO 정렬용).
#[derive(Debug, Clone)]
pub struct AllocationCandidate {
    pub stock_balance_id: Uuid,
    pub lot_no: String,
    pub received_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub available_qty: Decimal,
}

/// 정책(FEFO/FIFO)에 따라 할당 후보를 결정적 순서로 정렬한다.
pub fn sort_allocation_candidates(candidates: &mut [AllocationCandidate], rule: AllocationRule) {
    match rule {
        AllocationRule::Fefo => candidates.sort_by(|a, b| {
            a.expires_at
                .unwrap_or(DateTime::<Utc>::MAX_UTC)
                .cmp(&b.expires_at.unwrap_or(DateTime::<Utc>::MAX_UTC))
                .then_with(|| a.received_at.cmp(&b.received_at))
                .then_with(|| a.lot_no.cmp(&b.lot_no))
        }),
        AllocationRule::Fifo => candidates.sort_by(|a, b| {
            a.received_at
                .cmp(&b.received_at)
                .then_with(|| a.lot_no.cmp(&b.lot_no))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn negative_available_stock_is_blocked() {
        let s = StockInvariant {
            on_hand: Decimal::from(10),
            allocated: Decimal::from(4),
            hold: Decimal::from(2),
        };
        assert_eq!(s.available(), Decimal::from(4));
        assert!(s.try_allocate(Decimal::from(4)).is_ok());
        assert!(s.try_allocate(Decimal::from(5)).is_err());
    }

    #[test]
    fn battery_soc_exceeding_location_limit_is_rejected() {
        assert!(validate_hazmat_putaway(Some(Decimal::from(30)), Some(Decimal::from(50))).is_ok());
        assert!(validate_hazmat_putaway(Some(Decimal::from(65)), Some(Decimal::from(50))).is_err());
    }

    #[test]
    fn fefo_prioritizes_earliest_expiry() {
        let now = Utc::now();
        let mut list = vec![
            AllocationCandidate {
                stock_balance_id: Uuid::new_v4(),
                lot_no: "LOT-LATE".into(),
                received_at: now - Duration::days(10),
                expires_at: Some(now + Duration::days(90)),
                available_qty: Decimal::from(5),
            },
            AllocationCandidate {
                stock_balance_id: Uuid::new_v4(),
                lot_no: "LOT-SOON".into(),
                received_at: now - Duration::days(2),
                expires_at: Some(now + Duration::days(15)),
                available_qty: Decimal::from(5),
            },
        ];
        sort_allocation_candidates(&mut list, AllocationRule::Fefo);
        assert_eq!(list[0].lot_no, "LOT-SOON");
    }

    #[test]
    fn box_to_base_qty_conversion() {
        assert_eq!(
            convert_to_base_qty(Decimal::from(3), Decimal::from(24)).unwrap(),
            Decimal::from(72)
        );
    }
}
