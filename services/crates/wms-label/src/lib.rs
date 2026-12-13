// 대기업(삼성·LG) 표준 납품 라벨(ZPL) 및 수출 패킹 리스트 생성 엔진 (P3에서 rxing/printpdf 확장).

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// 납품 라벨 템플릿 유형 (G-WMS / Nexplant 벤치마킹).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LabelTemplate {
    SamsungStd,
    LgStd,
    Internal,
}

/// 라벨 생성 입력 페이로드.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShippingLabelInput {
    pub template: LabelTemplate,
    pub item_code: String,
    pub item_name: String,
    pub lot_no: String,
    pub serial_no: Option<String>,
    pub quantity: Decimal,
    pub uom: String,
    pub warehouse_code: String,
}

/// ZPL II 제어 문자 이스케이프(인젝션 방지).
fn sanitize_zpl(value: &str) -> String {
    value.replace(['^', '~', '\r', '\n'], " ")
}

/// 지브라 프린터용 ZPL II 납품 라벨 코드를 생성한다.
pub fn render_zpl_label(input: &ShippingLabelInput) -> String {
    let header = match input.template {
        LabelTemplate::SamsungStd => "SAMSUNG-VENDOR-STD",
        LabelTemplate::LgStd => "LG-VENDOR-STD",
        LabelTemplate::Internal => "AX-WMS-INTERNAL",
    };
    let item = sanitize_zpl(&input.item_code);
    let name = sanitize_zpl(&input.item_name);
    let lot = sanitize_zpl(&input.lot_no);
    let wh = sanitize_zpl(&input.warehouse_code);
    let qr_payload = match &input.serial_no {
        Some(sn) => format!("{}|{}|{}|{}", item, lot, sanitize_zpl(sn), input.quantity),
        None => format!("{}|{}|{}", item, lot, input.quantity),
    };

    format!(
        "^XA\n\
         ^FO30,20^A0N,28,28^FD{header}^FS\n\
         ^FO30,60^A0N,24,24^FDITEM: {item} ({name})^FS\n\
         ^FO30,95^A0N,24,24^FDLOT: {lot} / QTY: {qty} {uom}^FS\n\
         ^FO30,130^A0N,22,22^FDWH: {wh}^FS\n\
         ^FO30,165^BQN,2,5^FDQA,{qr_payload}^FS\n\
         ^XZ\n",
        qty = input.quantity,
        uom = sanitize_zpl(&input.uom),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_sanitized_samsung_zpl_label() {
        let zpl = render_zpl_label(&ShippingLabelInput {
            template: LabelTemplate::SamsungStd,
            item_code: "BAT-CELL-21700".into(),
            item_name: "21700 Cell^Test".into(),
            lot_no: "LOT-2026-01".into(),
            serial_no: Some("SN-0001".into()),
            quantity: Decimal::from(100),
            uom: "EA".into(),
            warehouse_code: "WH-P01-BAT".into(),
        });
        assert!(zpl.starts_with("^XA"));
        assert!(zpl.contains("SAMSUNG-VENDOR-STD"));
        assert!(zpl.contains("BAT-CELL-21700|LOT-2026-01|SN-0001|100"));
        assert!(!zpl.contains("Cell^Test"));
    }
}
