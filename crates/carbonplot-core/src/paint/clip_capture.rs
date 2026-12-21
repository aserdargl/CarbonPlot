//! Record clip operands for the native rasterizer before the painter merges them.
use std::sync::Arc;

use super::wide_stroke::ClipLayer;

pub type ClipElements = Vec<(u8, [f64; 2])>;

pub struct ClipCapture {
    layers: Option<Arc<Vec<ClipLayer>>>,
    stack: Vec<Option<Arc<Vec<ClipLayer>>>>,
}

impl ClipCapture {
    pub fn new() -> Self {
        Self {
            layers: Some(Arc::default()),
            stack: Vec::new(),
        }
    }

    pub fn save(&mut self) {
        self.stack.push(self.layers.clone());
    }

    pub fn restore(&mut self) {
        if let Some(layers) = self.stack.pop() {
            self.layers = layers;
        }
    }

    pub fn layers(&self) -> Option<Arc<Vec<ClipLayer>>> {
        self.layers.clone()
    }

    pub fn has_layers(&self, rectangles_only: bool) -> bool {
        self.layers.as_ref().is_some_and(|layers| {
            !layers.is_empty()
                && (!rectangles_only
                    || layers
                        .iter()
                        .all(|layer| matches!(layer, ClipLayer::Rectangles(_))))
        })
    }

    pub fn record(&mut self, operation: u8, identity: bool, layer: Option<ClipLayer>) {
        // Qt::NoClip and Qt::ReplaceClip both discard all preceding operands.
        if operation <= 1 {
            self.layers = Some(Arc::default());
            if operation == 0 {
                return;
            }
        }
        let supported = match (&self.layers, &layer) {
            (Some(prior), Some(ClipLayer::Rectangles(_))) => !prior
                .iter()
                .any(|layer| matches!(layer, ClipLayer::Path { .. })),
            (Some(_), Some(ClipLayer::Path { .. })) => true,
            _ => false,
        };
        if !identity || !supported {
            self.layers = None;
        } else if let (Some(prior), Some(layer)) = (&mut self.layers, layer) {
            Arc::make_mut(prior).push(layer);
        }
    }
}

impl Default for ClipCapture {
    fn default() -> Self {
        Self::new()
    }
}

/// Decode the QDataStream rectangle command. Qt stores inclusive bottom-right edges.
pub fn region_rectangles(bytes: &[u8], count: usize) -> Option<ClipLayer> {
    if bytes.len() != count.checked_mul(16)?.checked_add(12)? || bytes[4..8] != [0, 0, 0, 10] {
        return None;
    }
    let mut rectangles = Vec::with_capacity(count);
    for rectangle in bytes[12..].as_chunks::<16>().0 {
        let mut edges = [0; 4];
        for (edge, bytes) in edges.iter_mut().zip(rectangle.as_chunks::<4>().0) {
            *edge = i32::from_be_bytes(*bytes);
        }
        edges[2] = edges[2].checked_add(1)?;
        edges[3] = edges[3].checked_add(1)?;
        rectangles.push(edges);
    }
    Some(ClipLayer::Rectangles(rectangles))
}

pub fn path_layer(
    elements: ClipElements,
    device_bounds: Option<[i32; 4]>,
    antialias: bool,
    odd_even: bool,
) -> Option<ClipLayer> {
    if let Some(bounds) = device_bounds.filter(|_| rectangle_path(&elements)) {
        return Some(ClipLayer::Rectangles(vec![bounds]));
    }
    antialias.then_some(ClipLayer::Path { elements, odd_even })
}

fn rectangle_path(elements: &[(u8, [f64; 2])]) -> bool {
    let [(_, first), (_, second), (_, third), (_, fourth), (_, last)] = elements else {
        return false;
    };
    let points = [first, second, third, fourth];
    first == last
        && elements[1..].iter().all(|(kind, _)| *kind == 1)
        && elements.windows(2).all(|pair| {
            let [x0, y0] = pair[0].1;
            let [x1, y1] = pair[1].1;
            x0 == x1 || y0 == y1
        })
        && (0..2).all(|axis| {
            let Some(other) = points.iter().find(|point| point[axis] != first[axis]) else {
                return false;
            };
            points
                .iter()
                .all(|point| point[axis] == first[axis] || point[axis] == other[axis])
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_and_restore_recover_supported_layers() {
        let mut capture = ClipCapture::new();
        let rect = || Some(ClipLayer::Rectangles(vec![[0, 0, 10, 10]]));
        capture.record(1, true, rect());
        capture.save();
        capture.record(2, true, path_layer(Vec::new(), None, true, false));
        assert!(capture.has_layers(false));
        assert!(!capture.has_layers(true));
        capture.record(2, true, rect());
        assert!(!capture.has_layers(false));
        capture.restore();
        assert!(capture.has_layers(true));
        capture.record(2, false, rect());
        capture.record(1, true, rect());
        assert!(capture.has_layers(true));
        capture.record(0, false, None);
        assert!(!capture.has_layers(false));
    }
}
