// Next.js 웹 프론트엔드 헬스체크 엔드포인트 (:3002/api/health).
import { NextResponse } from "next/server";

export function GET() {
  return NextResponse.json({
    service: "ax-wms-web",
    status: "ok",
    timestampUtc: new Date().toISOString(),
  });
}
