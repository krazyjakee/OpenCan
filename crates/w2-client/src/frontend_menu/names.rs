//! External NAMES224 data consumed by the original Team random-name helper.
use super::*;

pub(super) const RECORD: u16 = 0x7ffa;
const MAX_BYTES: usize = 64 * 1024;

#[derive(Debug)]
pub struct RandomNames {
    names: Vec<Vec<u8>>,
}

impl RandomNames {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("Original random-name resource exceeds its bound.".to_owned());
        }
        // 482fae reduces a nonnegative 15-bit draw modulo header minus one.
        // Unselected suffix bytes are retained in the bundle, not interpreted.
        let count = dword(bytes, 0)?
            .checked_sub(1)
            .filter(|count| *count > 0)
            .ok_or("Original random-name resource has no selectable entries.")?
            as usize;
        let selected_bytes = count
            .checked_mul(17)
            .ok_or("Original random-name count overflows.")?;
        let slots = region(bytes, 4, selected_bytes)?;
        let mut names = Vec::with_capacity(count);
        for slot in slots.as_chunks::<17>().0 {
            let end = slot.iter().position(|byte| *byte == 0).ok_or(
                "Original random-name entry is not NUL terminated within its 17-byte slot.",
            )?;
            if end == 0 {
                return Err("Original random-name entry is empty.".to_owned());
            }
            // TeamFields already exposes arbitrary narrow bytes reversibly.
            // No code page or ASCII conversion is invented by this resource.
            names.push(slot[..end].to_vec());
        }
        Ok(Self { names })
    }

    pub fn choose<'a>(&'a self, random: &mut w2_content::FrontendRandom) -> &'a [u8] {
        &self.names[usize::from(random.next_u15()) % self.names.len()]
    }
}

pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    let Some(bytes) = resources.random_names()? else {
        return Ok(());
    };
    RandomNames::parse(bytes)?;
    if bundle.len() + 6 + bytes.len() > MAX_BUNDLE_BYTES {
        return Err(
            "Original random-name resources exceed the bounded frontend import.".to_owned(),
        );
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    bundle.extend_from_slice(bytes);
    Ok(())
}
