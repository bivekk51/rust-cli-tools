const DOTS: [[u8; 2]; 4] = [
    [0x01, 0x08],
    [0x02, 0x10],
    [0x04, 0x20],
    [0x40, 0x80],
];

pub fn sparkline(values: &[f64], peak: f64, width: usize) -> String {
    let cols = width * 2;
    let rows = 4usize;
    let mut cells = vec![0u8; width];

    if values.len() > 1 && peak > 0.0 {
        for px in 0..cols {
            let pos = px as f64 / (cols - 1) as f64 * (values.len() - 1) as f64;
            let i = pos as usize;
            let v = if i + 1 < values.len() {
                values[i] + (values[i + 1] - values[i]) * (pos - i as f64)
            } else {
                values[i]
            };

            let height = (v / peak * rows as f64 + 0.5) as usize;
            let height = height.min(rows);
            for y in (rows - height)..rows {
                cells[px / 2] |= DOTS[y][px % 2];
            }
        }
    }

    let mut s = String::with_capacity(width);
    for bits in cells {
        if bits == 0 {
            s.push(' ');
        } else {
            s.push(char::from_u32(0x2800 + bits as u32).unwrap());
        }
    }
    s
}
