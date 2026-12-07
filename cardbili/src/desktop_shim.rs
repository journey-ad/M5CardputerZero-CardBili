// 桌面预览窗口的鼠标兼容层：把底栏槽位点击映射为 0..4 槽位下标

const BAR_HEIGHT: f32 = 20.0;
const SLOT_HALF_WIDTH: f32 = 27.0;
const SLOT_CENTERS: [f32; 5] = [49.0, 106.0, 162.0, 217.0, 275.0];

/// 窗口逻辑坐标命中底栏槽位时返回对应槽位下标（0..=4）
pub fn bottom_bar_slot(x: f32, y: f32, view_height: f32) -> Option<u8> {
    if y < view_height - BAR_HEIGHT {
        return None;
    }
    SLOT_CENTERS
        .iter()
        .position(|center| (x - center).abs() <= SLOT_HALF_WIDTH)
        .map(|index| index as u8)
}
