//! Packs nest blocks deeper than naga's GLSL frontend allows its own callers (32 recursive steps):
//! Complementary picks a block's material in a tree of `if (mat < ...)` blocks around the
//! material's code, which itself nests calls (`pow2(pow2(pow2(...)))`). Such a stage translates,
//! and the frontend's thread has the stack for it even in an unoptimized build.
use horizon_shaders::{Origin, Preprocessed, Target, translate_composite};

fn stage(code: &str) -> Preprocessed {
    Preprocessed {
        code: code.into(),
        files: vec!["original.fsh".into()],
        lines: code
            .lines()
            .enumerate()
            .map(|(i, _)| Origin {
                file: 0,
                line: i as u32 + 1,
            })
            .collect(),
        version: Some((440, Some("compatibility".into()))),
        ..Default::default()
    }
}

#[test]
fn a_material_tree_sixty_blocks_deep_translates() {
    let depth = 60;
    let mut source = String::from(
        "uniform int mat;\nfloat pow2(float x) { return x * x; }\nvoid main() {\n    float e = 0.5;\n",
    );
    for level in 0..depth {
        source += &format!("    if (mat < {}) {{\n", depth - level);
    }
    source += "    e = clamp(pow2(pow2(pow2(smoothstep(0.0, 1.0, e * 0.28)))), 0.12, 0.4) * 1.3;\n";
    for _ in 0..depth {
        source += "    } else { e += 1.0; }\n";
    }
    source += "    gl_FragColor = vec4(e);\n}\n";
    translate_composite(
        &stage("void main() { gl_Position = gl_Vertex; }"),
        &stage(&source),
        Target::Window,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
}
