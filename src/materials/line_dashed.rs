//! Port of `three.js/src/materials/nodes/LineDashedNodeMaterial.js`, and the
//! dash inputs it shares with the `_useDash` branch of
//! [`Line2NodeMaterial`](crate::materials::line2).
//!
//! `LineDashedNodeMaterial` is a bare `NodeMaterial` with one override,
//! `setupVariants()`: it scales the geometry's `lineDistance` attribute in the
//! vertex stage, carries it to the fragment stage in a varying, and discards
//! the fragments whose distance falls in a gap. The distances come from
//! [`Line::compute_line_distances`](crate::objects::Line::compute_line_distances);
//! a line without the attribute reads 0 everywhere and draws solid, as three's
//! does after its "Vertex attribute not found" warning.

use crate::materials::MeshBasicNodeMaterial;
use crate::nodes::node::Type;
use crate::nodes::tsl::*;
use crate::nodes::NodeRef;

/// The four inputs of a dash, each the material's own node or the uniform
/// that reads its number.
pub(crate) struct Dash {
    /// `offsetNode ? float( offsetNode ) : materialLineDashOffset`.
    pub offset: NodeRef,
    /// `dashScaleNode ? float( dashScaleNode ) : materialLineScale`.
    pub scale: NodeRef,
    /// `dashSizeNode ? float( dashSizeNode ) : materialLineDashSize`.
    pub dash_size: NodeRef,
    /// `gapSizeNode ? float( gapSizeNode ) : materialLineGapSize`.
    pub gap_size: NodeRef,
}

impl Dash {
    pub(crate) fn of(material: &MeshBasicNodeMaterial) -> Self {
        let float_of = |node: &Option<NodeRef>, fallback: fn() -> NodeRef| match node {
            Some(node) => node.to(Type::F32),
            None => fallback(),
        };
        Dash {
            offset: match &material.offset_node {
                Some(node) => node.to(Type::F32),
                // `MaterialNode.LINE_DASH_OFFSET`: `( material.dashOffset ) ?
                // this.getFloat( scope ) : float( 0 )`. A program input, so
                // moving `dash_offset` off zero needs `set_needs_update`, as
                // it needs `needsUpdate` in three.
                None if material.dash_offset != 0.0 => material_line_dash_offset(),
                None => float(0.0),
            },
            scale: float_of(&material.dash_scale_node, material_line_scale),
            dash_size: float_of(&material.dash_size_node, material_line_dash_size),
            gap_size: float_of(&material.gap_size_node, material_line_gap_size),
        }
    }

    /// `dashSize.assign( dashSizeNode ); gapSize.assign( gapSizeNode );`.
    pub(crate) fn assign_sizes(&self) -> [NodeRef; 2] {
        [
            dash_size().assign(self.dash_size.clone()),
            gap_size().assign(self.gap_size.clone()),
        ]
    }
}

/// `distance.mod( dashSize.add( gapSize ) ).greaterThan( dashSize ).discard()`
/// — the plain `discard()`, an `if` around the statement.
pub(crate) fn discard_gaps(distance: NodeRef) -> NodeRef {
    if_then(
        distance
            .modulo(dash_size().add(gap_size()))
            .greater_than(dash_size()),
        vec![discard()],
    )
}

/// `LineDashedNodeMaterial.setupVariants()`.
pub(crate) fn setup_variants(material: &MeshBasicNodeMaterial, fragment: &mut Vec<NodeRef>) {
    let dash = Dash::of(material);
    fragment.extend(dash.assign_sizes());

    let line_distance = to_varying(
        None,
        attribute("lineDistance", Type::F32).mul(dash.scale.clone()),
    );
    // `offsetNode ? vLineDistance.add( offsetNode ) : vLineDistance`, where
    // the `offsetNode` local is never null: three adds a literal 0.
    fragment.push(discard_gaps(line_distance.add(dash.offset)));
}
