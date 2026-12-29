-- AX-WMS 12개 글로벌 거점(국내 3공장 · 해외 4공장 · 해외 5판매법인) 및 대표 로케이션 멱등 시드.

INSERT INTO wms.warehouses (id, code, name, company_code, plant_code, warehouse_type, country_code, timezone) VALUES
  ('10000000-0000-0000-0000-000000000001', 'WH-P01-MAIN', 'P01 국내 본사공장 중앙창고', 'AX', 'P01', 'MANUFACTURING', 'KR', 'Asia/Seoul'),
  ('10000000-0000-0000-0000-000000000002', 'WH-P02-BAT',  'P02 국내 배터리/ESS 전용창고', 'AX', 'P02', 'MANUFACTURING', 'KR', 'Asia/Seoul'),
  ('10000000-0000-0000-0000-000000000003', 'WH-P03-MED',  'P03 국내 의료/전장 클린창고', 'AX', 'P03', 'MANUFACTURING', 'KR', 'Asia/Seoul'),
  ('10000000-0000-0000-0000-000000000004', 'WH-P04-CN',   'P04 중국 제조사업장 창고', 'AX', 'P04', 'MANUFACTURING', 'CN', 'Asia/Shanghai'),
  ('10000000-0000-0000-0000-000000000005', 'WH-P05-VN',   'P05 베트남 제조사업장 창고', 'AX', 'P05', 'MANUFACTURING', 'VN', 'Asia/Ho_Chi_Minh'),
  ('10000000-0000-0000-0000-000000000006', 'WH-P06-US',   'P06 미국 제조사업장 창고', 'AX', 'P06', 'MANUFACTURING', 'US', 'America/Chicago'),
  ('10000000-0000-0000-0000-000000000007', 'WH-P07-MX',   'P07 멕시코 제조사업장 창고', 'AX', 'P07', 'MANUFACTURING', 'MX', 'America/Monterrey'),
  ('10000000-0000-0000-0000-000000000008', 'WH-S01-US',   'S01 미국 판매법인 물류허브', 'AX', 'S01', 'SALES_HUB', 'US', 'America/Los_Angeles'),
  ('10000000-0000-0000-0000-000000000009', 'WH-S02-DE',   'S02 유럽(독일) 판매법인 허브', 'AX', 'S02', 'SALES_HUB', 'DE', 'Europe/Berlin'),
  ('10000000-0000-0000-0000-000000000010', 'WH-S03-JP',   'S03 일본 판매법인 물류허브', 'AX', 'S03', 'SALES_HUB', 'JP', 'Asia/Tokyo'),
  ('10000000-0000-0000-0000-000000000011', 'WH-S04-CN',   'S04 중국 판매법인 보세허브', 'AX', 'S04', 'BONDED', 'CN', 'Asia/Shanghai'),
  ('10000000-0000-0000-0000-000000000012', 'WH-S05-SG',   'S05 동남아(싱가포르) 보세허브', 'AX', 'S05', 'BONDED', 'SG', 'Asia/Singapore')
ON CONFLICT (company_code, code) DO NOTHING;

INSERT INTO wms.locations (id, warehouse_id, code, type, zone_code, rack_code, bay_no, level_no, hazmat_class, max_soc_pct, temp_zone) VALUES
  ('20000000-0000-0000-0000-000000000001', '10000000-0000-0000-0000-000000000001', 'A01-01-01', 'STORAGE', 'GEN', 'A01', 1, 1, NULL, NULL, 'AMBIENT'),
  ('20000000-0000-0000-0000-000000000002', '10000000-0000-0000-0000-000000000002', 'BAT-01-01', 'STORAGE', 'HAZ-BAT', 'B01', 1, 1, 'LI-ION', 50.00, 'COOL'),
  ('20000000-0000-0000-0000-000000000003', '10000000-0000-0000-0000-000000000003', 'CLN-01-01', 'STORAGE', 'CLEAN-MED', 'C01', 1, 1, NULL, NULL, 'CLEANROOM'),
  ('20000000-0000-0000-0000-000000000004', '10000000-0000-0000-0000-000000000008', 'US-A01-01', 'STORAGE', 'OMNI', 'U01', 1, 1, NULL, NULL, 'AMBIENT'),
  ('20000000-0000-0000-0000-000000000005', '10000000-0000-0000-0000-000000000011', 'BND-01-01', 'STORAGE', 'BONDED', 'D01', 1, 1, NULL, NULL, 'AMBIENT')
ON CONFLICT (warehouse_id, code) DO NOTHING;
