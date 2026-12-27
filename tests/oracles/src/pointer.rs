//! What a JSON Pointer names, by the words of RFC 6901, so that a path can be followed by somebody who did not write it.

use jstrict::{Member, ValueRef, View};

/// Every value that `pointer` names in `root`. There are several where a key is there more than once, because section 4 calls
/// such a pointer undefined, and none where the text is no pointer or leads nowhere.
#[must_use]
pub fn values_at<'a>(root: ValueRef<'a>, pointer: &str) -> Vec<ValueRef<'a>> {
    let mut steps = pointer.split('/');
    // Section 3: `json-pointer = *( "/" reference-token )`, so nothing stands in front of the first `/`.
    if steps.next() != Some("") {
        return Vec::new();
    }
    let mut found = vec![root];
    for step in steps {
        found = found.into_iter().flat_map(|value| parts_at(value, step)).collect();
    }
    found
}

/// What one step names in a value.
fn parts_at<'a>(value: ValueRef<'a>, step: &str) -> Vec<ValueRef<'a>> {
    match value.view() {
        View::Array(items) => index(step).and_then(|index| items.iter().nth(index)).into_iter().collect(),
        View::Object(object) => {
            let key = unescaped(step);
            let members = object.members().filter(|member| Some(member.key()) == key.as_deref());
            members.map(Member::value).collect()
        }
        View::Null | View::Bool(_) | View::Number(_) | View::String(_) => Vec::new(),
    }
}

/// Section 4: `array-index = %x30 / ( %x31-39 *(%x30-39) )`, a number without a zero in front.
fn index(step: &str) -> Option<usize> {
    let is_index = step == "0" || !step.starts_with('0') && step.bytes().all(|byte| byte.is_ascii_digit());
    step.parse().ok().filter(|_| is_index)
}

/// Section 4: first every `~1` becomes a `/`, then every `~0` a `~`. By section 3 no other character stands behind a `~`.
fn unescaped(step: &str) -> Option<String> {
    let is_escaped = step.split('~').skip(1).all(|rest| rest.starts_with(['0', '1']));
    is_escaped.then(|| step.replace("~1", "/").replace("~0", "~"))
}

#[cfg(test)]
mod tests;
