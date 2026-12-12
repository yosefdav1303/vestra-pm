use super::brand;

#[test]
fn brand_colors_follow_the_sender() {
    assert_eq!(brand("whatsapp"), "#25D366");
    assert_eq!(brand("telegram"), "#229ED9");
    assert_eq!(brand("discord"), "#5865F2");
    assert_eq!(brand("outlook"), "#0f6cbd");
    assert_eq!(brand("other"), "#b8c0cc");
}
