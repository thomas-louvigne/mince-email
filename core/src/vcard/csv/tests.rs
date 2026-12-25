//! The files of each program, read as cards.

use super::*;
use crate::contact::{Contact, ContactId, Labeled};

fn contacts(text: &str) -> Vec<Contact> { read(text).unwrap().0.iter().map(|f| crate::vcard::read(ContactId::default(), &f.card("u1")).unwrap()).collect() }
fn values(all: &[Labeled]) -> Vec<(&str, &str)> { all.iter().map(|l| (l.kind.as_str(), l.value.as_str())).collect() }

#[test]
fn google() {
    let file = "First Name,Middle Name,Last Name,File As,Organization Name,Organization Department,Birthday,Notes,Photo,Labels,E-mail 1 - Label,E-mail 1 - Value,E-mail 2 - Label,E-mail 2 - Value,Phone 1 - Label,Phone 1 - Value,\
Address 1 - Label,Address 1 - Formatted,Address 1 - Street,Address 1 - City,Address 1 - Postal Code,Relation 1 - Label,Relation 1 - Value,Phonetic First Name\n\
Ann,Mary,Lee,,\"Vélos, SA\",Atelier,1980-02-03,\"one\ntwo\",https://x.org/p,Amis ::: * myContacts ::: * family,* Home,ann@x.org,Club,a@c.org ::: b@c.org,Mobile,+33 6 ::: 01 23,Work,\"1 rue\nLyon 69001\",1 rue,Lyon,69001,Spouse,Bob,An\n\
,,,,Mairie,,03/04/1980,,,* myContacts,,,,,Work Fax,04,Home,\"2 rue Haute, Lyon\",,Lyon,,,,\n\
,,,,,,,only a note,,* myContacts,,,,,,,,,,,,,,\n";
    let all = contacts(file);
    let (ann, town) = (&all[0], &all[1]);
    assert_eq!((all.len(), read(file).unwrap().1), (2, 1));
    assert_eq!((ann.name.as_str(), ann.first.as_str(), ann.last.as_str(), ann.organization.as_str(), ann.birthday.as_str()), ("Ann Mary Lee", "Ann", "Lee", "Vélos, SA", "1980-02-03"));
    assert_eq!(values(&ann.emails), [("home", "ann@x.org"), ("Club", "a@c.org"), ("Club", "b@c.org")]);
    assert_eq!(values(&ann.phones), [("cell", "+33 6"), ("cell", "01 23")]);
    assert_eq!(values(&ann.addresses), [("work", "1 rue, Lyon, 69001")]);
    // What has no place is in the note
    assert_eq!((ann.note.as_str(), ann.labels.join("|").as_str()), ("one\ntwo\nSpouse: Bob\nPhonetic First Name: An", "Amis|family"));
    let card = read(file).unwrap().0[0].card("u1");
    for line in ["UID:u1", "N:Lee;Ann;Mary;;", "ORG:Vélos\\, SA;Atelier", "PHOTO;VALUE=uri:https://x.org/p"] { assert!(card.contains(line), "{line} in {card}"); }
    // An address Google could not cut is kept whole, a date it could not tell as it is
    assert_eq!((town.name.as_str(), town.note.as_str(), values(&town.addresses)), ("Mairie", "Birthday: 03/04/1980", vec![("home", "2 rue Haute, Lyon")]));
    assert!(town.labels.is_empty() && town.birthday.is_empty());
}

#[test]
fn google_before() {
    let all = contacts("Name,Given Name,Additional Name,Family Name,Group Membership,E-mail 1 - Type,E-mail 1 - Value,Organization 1 - Name,Organization 1 - Title\nDr Ann Lee,Ann,,Lee,* myContacts ::: Amis,* Work,ann@x.org,Vélos,Boss\n");
    assert_eq!((all[0].name.as_str(), all[0].last.as_str(), all[0].organization.as_str(), all[0].labels.join("|").as_str()), ("Dr Ann Lee", "Lee", "Vélos", "Amis"));
    assert_eq!((values(&all[0].emails), all[0].note.as_str()), (vec![("work", "ann@x.org")], ""));
}

#[test]
fn outlook() {
    let all = contacts("Title,First Name,Last Name,Company,E-mail Address,E-mail Type,E-mail 2 Address,Mobile Phone,Business Phone,Home Street,Home City,Home Postal Code,Home Country/Region,Birthday,Categories,Priority\nMrs,Ann,Lee,Vélos,ann@x.org,SMTP,a@y.org,06,01,1 rue,Lyon,69001,France,0/0/00,Amis;Club,Normal\n");
    let a = &all[0];
    assert_eq!((a.name.as_str(), a.note.as_str(), a.labels.join("|").as_str()), ("Mrs Ann Lee", "", "Amis|Club"));
    assert_eq!((values(&a.emails), values(&a.phones), values(&a.addresses)), (vec![("", "ann@x.org"), ("", "a@y.org")], vec![("cell", "06"), ("work", "01")], vec![("home", "1 rue, Lyon, 69001, France")]));
}

#[test]
fn simple_tables() {
    let all = contacts("Nom;Prénom;Courriel;Téléphone;Ville\nLee;Ann;ann@x.org;06 12;Lyon\n;;b@x.org;;\n");
    assert_eq!((all[0].name.as_str(), all[0].note.as_str(), all[1].name.as_str()), ("Ann Lee", "Ville: Lyon", "b@x.org"));
    assert_eq!(contacts("name,email\nAnn Lee,a@x.org")[0].name, "Ann Lee");
    // Not a table of contacts, and nothing that could make another property
    for not in ["", "First Name", "a,b\n1,2", "Name,Notes\n,x"] { assert_eq!(read(not), Err("error_csv_unknown")); }
    assert!(!read("name\n\"a\r\nTEL:1\"").unwrap().0[0].card("u").contains("\r\nTEL"));
}
