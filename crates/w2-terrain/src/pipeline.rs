use crate::{
    CELL_HEIGHT, CELL_WIDTH, Error, HEIGHT, IndexedImage, Inputs, Mode, MonoImage, Output, Request,
    Trace, WIDTH,
};
use alloc::vec::Vec;
use w2_content::generation_random::{GenerationRandom, generation_prelude};

/// Execute one explicit job. Every random word belongs to the request; the
/// callback can cancel after actual work starts, including recursive geometry.
/// Output is returned atomically and no partially constructed image is exposed.
pub fn generate(
    request: Request,
    inputs: Inputs<'_>,
    mut checkpoint: impl FnMut() -> Result<(), Error>,
) -> Result<Output, Error> {
    request.validate()?;
    checkpoint()?;
    let graffiti = request.mode == Mode::Grafitti;
    if graffiti != inputs.drawing.is_some() {
        return Err(Error::InvalidDrawing);
    }
    let decorated = matches!(request.mode, Mode::Generate | Mode::Grafitti);
    if decorated {
        inputs.theme.ok_or(Error::InvalidTheme)?.validate()?;
    }
    let mut image = IndexedImage::new(WIDTH as u16, HEIGHT as u16, alloc::vec![0;WIDTH*HEIGHT])?;
    if let Some(drawing) = inputs.drawing {
        if drawing.width as usize != WIDTH
            || drawing.height as usize != HEIGHT
            || drawing.rows.len() != WIDTH / 8 * HEIGHT
        {
            return Err(Error::InvalidDrawing);
        }
        for y in 0..HEIGHT {
            checkpoint()?;
            for x in 0..WIDTH {
                image.pixels[y * WIDTH + x] = u8::from(drawing.get(x as i32, y as i32));
            }
        }
    }
    let prelude = if graffiti {
        generation_prelude(u32::MAX, 0, 0)
    } else {
        generation_prelude(
            request.shape_seed,
            i32::from(request.roughness[0]),
            i32::from(request.roughness[1]),
        )
    };
    let (scalar, after_geometry, control_points) = if graffiti {
        (request.border_scalar, prelude.random.state(), Vec::new())
    } else {
        crate::geometry::shape(
            &mut image,
            prelude,
            request.mode,
            request.math_profile,
            &mut checkpoint,
        )?
    };
    checkpoint()?;
    if !decorated {
        let mono = if request.mode == Mode::Thumbnail {
            let mut compact = IndexedImage::new(
                (WIDTH / 12) as u16,
                (HEIGHT / 12) as u16,
                alloc::vec![0;WIDTH/12*(HEIGHT/12)],
            )?;
            for y in 0..HEIGHT / 12 {
                for x in 0..WIDTH / 12 {
                    compact.pixels[y * (WIDTH / 12) + x] = image.get(x as i32, y as i32);
                }
            }
            MonoImage::from_indexed(&compact)
        } else {
            MonoImage::from_indexed(&image)
        };
        return Ok(Output {
            source_drawing: None,
            mode: request.mode,
            scalar,
            color: None,
            palette: Vec::new(),
            masks: [mono.clone(), mono],
            reservations: MonoImage::new(
                CELL_WIDTH as u16,
                CELL_HEIGHT as u16,
                alloc::vec![0;CELL_WIDTH.div_ceil(8)*CELL_HEIGHT],
            )?,
            placements: Vec::new(),
            trace: Trace {
                prelude,
                after_geometry,
                after_objects: after_geometry,
                after_placements: after_geometry,
                control_points,
            },
        });
    }
    let theme = inputs.theme.ok_or(Error::InvalidTheme)?;
    let source_drawing = Some(MonoImage::from_indexed(&image));
    crate::paint::texture(&mut image, theme, &mut checkpoint)?;
    let mono = MonoImage::from_indexed(&image);
    let mut masks = [mono.clone(), mono];
    // Original modes 0/1 install a separate decoration seed at this boundary.
    let mut random = GenerationRandom::new(request.decoration_seed);
    let mut cells = crate::objects::Cells::new();
    crate::objects::decorate(
        &mut image,
        &mut masks,
        &mut cells,
        theme,
        request.object_amount,
        &mut random,
        &mut checkpoint,
    )?;
    let after_objects = random.state();
    // Whole-map recomputation is observable: prior 3/0x80 marks are replaced.
    cells.classify(
        &image,
        [0, 0],
        [CELL_WIDTH as i32, CELL_HEIGHT as i32],
        &mut checkpoint,
    )?;
    let placements = crate::placement::place(
        &mut image,
        &mut masks,
        &mut cells,
        theme,
        &mut random,
        &mut checkpoint,
    )?;
    let mut reservations = MonoImage::new(
        CELL_WIDTH as u16,
        CELL_HEIGHT as u16,
        alloc::vec![0;CELL_WIDTH.div_ceil(8)*CELL_HEIGHT],
    )?;
    for y in 0..CELL_HEIGHT {
        checkpoint()?;
        for x in 0..CELL_WIDTH {
            reservations.set(
                x as i32,
                y as i32,
                cells.get(x as i32, y as i32) & 0x80 != 0,
            );
        }
    }
    let palette = crate::paint::compact(&mut image, &theme.palette);
    checkpoint()?;
    Ok(Output {
        source_drawing,
        mode: request.mode,
        scalar,
        color: Some(image),
        palette,
        masks,
        reservations,
        placements,
        trace: Trace {
            prelude,
            after_geometry,
            after_objects,
            after_placements: random.state(),
            control_points,
        },
    })
}
