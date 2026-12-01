#![allow(dead_code)]

pub mod dashboard;
pub mod events;
pub mod settings;

pub(crate) fn month_title(month_key: &str) -> String {
    let Some((year, month)) = month_key.split_once('-') else {
        return month_key.to_string();
    };
    let month_name = match month {
        "01" => "Janvier",
        "02" => "Février",
        "03" => "Mars",
        "04" => "Avril",
        "05" => "Mai",
        "06" => "Juin",
        "07" => "Juillet",
        "08" => "Août",
        "09" => "Septembre",
        "10" => "Octobre",
        "11" => "Novembre",
        "12" => "Décembre",
        _ => return month_key.to_string(),
    };
    format!("{} {}", month_name, year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_titles_are_french_and_include_the_year() {
        assert_eq!(month_title("2026-12"), "Décembre 2026");
        assert_eq!(month_title("2027-01"), "Janvier 2027");
    }
}
