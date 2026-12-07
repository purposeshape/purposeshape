//! Each part's product-local bounding box as the OCCT kernel measures it:
//! the union of its solids' boxes. The generator composes assembly boxes
//! from these without a kernel.

use std::collections::HashMap;
use std::fmt::Display;

use reify_foreign_module::{Aabb, ForeignError};
use reify_ir::{ProductKind, ProductRef};
use reify_kernel_occt::{OcctKernel, StepDocument};

/// The box of every part with at least one solid, in metres.
pub fn part_aabbs(doc: &StepDocument) -> Result<HashMap<ProductRef, Aabb>, ForeignError> {
    let unreadable = |error: &dyn Display| ForeignError::SourceUnreadable {
        path: doc.path().to_path_buf(),
        detail: error.to_string(),
    };
    let mut kernel = OcctKernel::new();
    let mut boxes = HashMap::new();
    for node in doc.tree().products() {
        let ProductKind::Part { solid_count } = node.kind else {
            continue;
        };
        let mut part: Option<Aabb> = None;
        for index in 0..solid_count {
            let body = kernel
                .import_step_body(doc, &node.product, index)
                .map_err(|error| unreadable(&error))?;
            let [min, max] = kernel.bounds(body.id).map_err(|error| unreadable(&error))?;
            let body = Aabb { min, max };
            part = Some(part.map_or(body, |part| part.union(&body)));
        }
        if let Some(part) = part {
            boxes.insert(node.product.clone(), part);
        }
    }
    Ok(boxes)
}
