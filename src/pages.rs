//! `1-3, 5, 8-`처럼 입력한 페이지 범위.
use crate::error::{Error, Result};

/// 첫 페이지와 마지막 페이지. 1부터 세며 둘 다 포함합니다.
pub type Range = (usize, usize);

/// 끝을 비운 범위는 마지막 페이지까지입니다.
type Written = (usize, Option<usize>);

fn parse(text: &str) -> Result<Vec<Written>> {
    let invalid =
        |part: &str| Error::new(format!("페이지 범위를 이해할 수 없습니다: '{part}'. 1-3, 5, 8- 처럼 입력하세요."));
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let number =
                |value: &str| value.trim().parse::<usize>().ok().filter(|page| *page > 0).ok_or_else(|| invalid(part));
            let Some((first, last)) = part.split_once(['-', '~']) else {
                let page = number(part)?;
                return Ok((page, Some(page)));
            };
            let first = if first.trim().is_empty() && !last.trim().is_empty() { 1 } else { number(first)? };
            let last = if last.trim().is_empty() { None } else { Some(number(last)?) };
            if last.is_some_and(|last| last < first) { Err(invalid(part)) } else { Ok((first, last)) }
        })
        .collect()
}

/// PDF를 열기 전에 알 수 있는 입력 오류만 확인합니다.
pub fn check(text: &str) -> Result<()> {
    parse(text).map(drop)
}

/// 입력한 순서대로 범위를 돌려줍니다. 비어 있으면 빈 목록이고, 같은 범위는 한 번만 사용합니다.
pub fn resolve(text: &str, count: usize) -> Result<Vec<Range>> {
    let mut ranges = Vec::new();
    for (first, last) in parse(text)? {
        let last = last.unwrap_or(count);
        if first > count || last > count {
            return Err(Error::new(format!("이 PDF는 {count}페이지까지 있습니다. 페이지 범위를 확인해 주세요.")));
        }
        if !ranges.contains(&(first, last)) {
            ranges.push((first, last));
        }
    }
    Ok(ranges)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_read_in_order() {
        assert_eq!(resolve(" 5, 1-3,7 ~ 8 ,9-, -2, 5,", 10).unwrap(), [(5, 5), (1, 3), (7, 8), (9, 10), (1, 2)]);
        assert!(resolve(" , ", 3).unwrap().is_empty());
    }

    #[test]
    fn mistakes_are_explained() {
        for text in ["0", "a", "3-1", "-", "1-2-3", "1 2", "1.5", "99999999999999999999999"] {
            assert!(check(text).unwrap_err().to_string().contains("이해할 수 없습니다"), "{text}");
        }
        for text in ["4", "2-4", "5-"] {
            assert!(check(text).is_ok());
            assert!(resolve(text, 3).unwrap_err().to_string().contains("3페이지까지"), "{text}");
        }
    }
}
