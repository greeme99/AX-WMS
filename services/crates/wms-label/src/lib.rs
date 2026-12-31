// 대기업(삼성·LG) 표준 납품 라벨(ZPL II) 및 수출 패킹 리스트(Export Packing List) 생성 엔진.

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

/// 수출 패킹 리스트 개별 품목 라인.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackingListLine {
    pub carton_no: String,
    pub item_code: String,
    pub item_name: String,
    pub lot_no: String,
    pub quantity: Decimal,
    pub uom: String,
    pub net_weight_kg: Decimal,
    pub gross_weight_kg: Decimal,
}

/// 수출 패킹 리스트 생성 요청 (보세·해외 5개국 판매법인 납품용).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackingListInput {
    pub invoice_no: String,
    pub shipper: String,
    pub consignee: String,
    pub destination_country: String,
    pub incoterms: String,
    pub lines: Vec<PackingListLine>,
}

/// 수출 패킹 리스트 집계 및 CSV/요약 출력.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackingListDocument {
    pub invoice_no: String,
    pub total_cartons: usize,
    pub total_quantity: Decimal,
    pub total_net_weight_kg: Decimal,
    pub total_gross_weight_kg: Decimal,
    pub csv: String,
}

/// ZPL II 제어 문자 이스케이프(인젝션 방지).
fn sanitize_zpl(value: &str) -> String {
    value.replace(['^', '~', '\r', '\n'], " ")
}

/// CSV 필드 이스케이프.
fn sanitize_csv(value: &str) -> String {
    let cleaned = value.replace(['\r', '\n'], " ");
    if cleaned.contains(',') || cleaned.contains('"') {
        format!("\"{}\"", cleaned.replace('"', "\"\""))
    } else {
        cleaned
    }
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

/// 수출 패킹 리스트 집계 및 CSV 문서를 생성한다.
pub fn render_packing_list(input: &PackingListInput) -> PackingListDocument {
    let mut total_qty = Decimal::ZERO;
    let mut total_net = Decimal::ZERO;
    let mut total_gross = Decimal::ZERO;
    let mut csv = String::from(
        "InvoiceNo,Shipper,Consignee,DestCountry,Incoterms,CartonNo,ItemCode,ItemName,LotNo,Qty,UOM,NetKg,GrossKg\n",
    );

    for line in &input.lines {
        total_qty += line.quantity;
        total_net += line.net_weight_kg;
        total_gross += line.gross_weight_kg;
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            sanitize_csv(&input.invoice_no),
            sanitize_csv(&input.shipper),
            sanitize_csv(&input.consignee),
            sanitize_csv(&input.destination_country),
            sanitize_csv(&input.incoterms),
            sanitize_csv(&line.carton_no),
            sanitize_csv(&line.item_code),
            sanitize_csv(&line.item_name),
            sanitize_csv(&line.lot_no),
            line.quantity,
            sanitize_csv(&line.uom),
            line.net_weight_kg,
            line.gross_weight_kg,
        ));
    }

    PackingListDocument {
        invoice_no: input.invoice_no.clone(),
        total_cartons: input.lines.len(),
        total_quantity: total_qty,
        total_net_weight_kg: total_net,
        total_gross_weight_kg: total_gross,
        csv,
    }
}

/// PDF 텍스트 리터럴 이스케이프.
fn escape_pdf_text(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_ascii() && !c.is_control() { c } else { ' ' })
        .collect::<String>()
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

/// 순수 Rust로 표준 PDF 1.4 문서(Helvetica 폰트, 다중 라인)를 생성한다.
fn build_simple_pdf(title: &str, lines: &[String]) -> Vec<u8> {
    let mut stream = String::from("BT\n/F1 14 Tf\n40 780 Td\n");
    stream.push_str(&format!("({}) Tj\n/F1 10 Tf\n0 -24 Td\n", escape_pdf_text(title)));
    for line in lines {
        stream.push_str(&format!("({}) Tj\n0 -16 Td\n", escape_pdf_text(line)));
    }
    stream.push_str("ET\n");

    let objects = [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string(),
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string(),
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n".to_string(),
        "4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_string(),
        format!(
            "5 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            stream.len(),
            stream
        ),
    ];

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for obj in &objects {
        offsets.push(pdf.len());
        pdf.extend_from_slice(obj.as_bytes());
    }
    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for off in offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

/// 대기업 표준 납품 라벨 PDF(1.4) 바이트를 생성한다.
pub fn render_pdf_label(input: &ShippingLabelInput) -> Vec<u8> {
    let header = match input.template {
        LabelTemplate::SamsungStd => "SAMSUNG VENDOR STANDARD SHIPPING LABEL",
        LabelTemplate::LgStd => "LG VENDOR STANDARD SHIPPING LABEL",
        LabelTemplate::Internal => "AX-WMS INTERNAL SHIPPING LABEL",
    };
    let qr_payload = match &input.serial_no {
        Some(sn) => format!("{}|{}|{}|{}", input.item_code, input.lot_no, sn, input.quantity),
        None => format!("{}|{}|{}", input.item_code, input.lot_no, input.quantity),
    };
    let lines = vec![
        format!("Warehouse: {}", input.warehouse_code),
        format!("Item Code: {} ({})", input.item_code, input.item_name),
        format!("LOT No:    {}", input.lot_no),
        format!("Serial No: {}", input.serial_no.as_deref().unwrap_or("-")),
        format!("Quantity:  {} {}", input.quantity, input.uom),
        format!("QR/Barcode Payload: {}", qr_payload),
    ];
    build_simple_pdf(header, &lines)
}

/// 수출 패킹 리스트 PDF(1.4) 바이트를 생성한다.
pub fn render_packing_list_pdf(input: &PackingListInput) -> Vec<u8> {
    let doc = render_packing_list(input);
    let mut lines = vec![
        format!("Invoice No: {} | Incoterms: {}", input.invoice_no, input.incoterms),
        format!("Shipper:    {}", input.shipper),
        format!("Consignee:  {} ({})", input.consignee, input.destination_country),
        format!(
            "Totals:     {} cartons | Qty {} | Net {} kg | Gross {} kg",
            doc.total_cartons, doc.total_quantity, doc.total_net_weight_kg, doc.total_gross_weight_kg
        ),
        "----------------------------------------------------------------".to_string(),
    ];
    for l in &input.lines {
        lines.push(format!(
            "{} | {} | LOT {} | {} {} | {}/{} kg",
            l.carton_no, l.item_code, l.lot_no, l.quantity, l.uom, l.net_weight_kg, l.gross_weight_kg
        ));
    }
    build_simple_pdf("AX-WMS EXPORT PACKING LIST", &lines)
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

    #[test]
    fn renders_export_packing_list_totals_and_csv() {
        let doc = render_packing_list(&PackingListInput {
            invoice_no: "INV-2026-001".into(),
            shipper: "AX Corp KR".into(),
            consignee: "AX USA Hub".into(),
            destination_country: "US".into(),
            incoterms: "CIF".into(),
            lines: vec![
                PackingListLine {
                    carton_no: "CTN-01".into(),
                    item_code: "MED-DEV-01".into(),
                    item_name: "Sensor, A".into(),
                    lot_no: "LOT-M1".into(),
                    quantity: Decimal::from(50),
                    uom: "EA".into(),
                    net_weight_kg: Decimal::from(10),
                    gross_weight_kg: Decimal::from(12),
                },
                PackingListLine {
                    carton_no: "CTN-02".into(),
                    item_code: "FLT-WTR-02".into(),
                    item_name: "Filter B".into(),
                    lot_no: "LOT-F1".into(),
                    quantity: Decimal::from(20),
                    uom: "BOX".into(),
                    net_weight_kg: Decimal::from(15),
                    gross_weight_kg: Decimal::from(18),
                },
            ],
        });
        assert_eq!(doc.total_cartons, 2);
        assert_eq!(doc.total_quantity, Decimal::from(70));
        assert_eq!(doc.total_net_weight_kg, Decimal::from(25));
        assert_eq!(doc.total_gross_weight_kg, Decimal::from(30));
        assert!(doc.csv.contains("\"Sensor, A\""));
    }

    #[test]
    fn renders_valid_pdf_label_and_packing_list() {
        let pdf = render_pdf_label(&ShippingLabelInput {
            template: LabelTemplate::LgStd,
            item_code: "MED-01".into(),
            item_name: "Diagnostic Probe".into(),
            lot_no: "LOT-M9".into(),
            serial_no: Some("SN-99".into()),
            quantity: Decimal::from(10),
            uom: "EA".into(),
            warehouse_code: "WH-US-HUB".into(),
        });
        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        assert!(pdf.ends_with(b"%%EOF\n"));

        let pl_pdf = render_packing_list_pdf(&PackingListInput {
            invoice_no: "INV-PDF-1".into(),
            shipper: "AX KR".into(),
            consignee: "AX EU".into(),
            destination_country: "DE".into(),
            incoterms: "DDP".into(),
            lines: vec![PackingListLine {
                carton_no: "C1".into(),
                item_code: "FLT-01".into(),
                item_name: "Filter".into(),
                lot_no: "L1".into(),
                quantity: Decimal::from(5),
                uom: "BOX".into(),
                net_weight_kg: Decimal::from(8),
                gross_weight_kg: Decimal::from(9),
            }],
        });
        assert!(pl_pdf.starts_with(b"%PDF-1.4\n"));
        assert!(pl_pdf.ends_with(b"%%EOF\n"));
    }
}
