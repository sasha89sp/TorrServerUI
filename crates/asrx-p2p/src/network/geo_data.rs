//! Compact built-in offline directory of countries and major cities (~40 KB compiled, zero network dependency).
//! Format per entry: `(iso2_lowercase, name_ru, name_en, cities: &[(slug, display_ru, display_en)])`.

pub type CityEntry = (&'static str, &'static str, &'static str);
pub type CountryEntry = (&'static str, &'static str, &'static str, &'static [CityEntry]);

pub const GEO_COUNTRIES: &[CountryEntry] = &[
    ("ru", "Россия", "Russia", &[
        ("moscow", "Москва", "Moscow"), ("saint_petersburg", "Санкт-Петербург", "Saint Petersburg"),
        ("novosibirsk", "Новосибирск", "Novosibirsk"), ("yekaterinburg", "Екатеринбург", "Yekaterinburg"),
        ("kazan", "Казань", "Kazan"), ("nizhny_novgorod", "Нижний Новгород", "Nizhny Novgorod"),
        ("chelyabinsk", "Челябинск", "Chelyabinsk"), ("krasnoyarsk", "Красноярск", "Krasnoyarsk"),
        ("samara", "Самара", "Samara"), ("ufa", "Уфа", "Ufa"),
        ("rostov_on_don", "Ростов-на-Дону", "Rostov-on-Don"), ("omsk", "Омск", "Omsk"),
        ("krasnodar", "Краснодар", "Krasnodar"), ("voronezh", "Воронеж", "Voronezh"),
        ("perm", "Пермь", "Perm"), ("volgograd", "Волгоград", "Volgograd"),
        ("saratov", "Саратов", "Saratov"), ("tyumen", "Тюмень", "Tyumen"),
        ("tolyatti", "Тольятти", "Tolyatti"), ("izhevsk", "Ижевск", "Izhevsk"),
        ("barnaul", "Барнаул", "Barnaul"), ("irkutsk", "Иркутск", "Irkutsk"),
        ("khabarovsk", "Хабаровск", "Khabarovsk"), ("vladivostok", "Владивосток", "Vladivostok"),
        ("yaroslavl", "Ярославль", "Yaroslavl"), ("tomsk", "Томск", "Tomsk"),
        ("kemerovo", "Кемерово", "Kemerovo"), ("orenburg", "Оренбург", "Orenburg"),
        ("ryazan", "Рязань", "Ryazan"), ("astrakhan", "Астрахань", "Astrakhan"),
        ("penza", "Пенза", "Penza"), ("kaliningrad", "Калининград", "Kaliningrad"),
        ("lipetsk", "Липецк", "Lipetsk"), ("tula", "Тула", "Tula"),
        ("kirov", "Киров", "Kirov"), ("cheboksary", "Чебоксары", "Cheboksary"),
        ("sochi", "Сочи", "Sochi"), ("kursk", "Курск", "Kursk"),
        ("stavropol", "Ставрополь", "Stavropol"), ("ulan_ude", "Улан-Удэ", "Ulan-Ude"),
        ("tver", "Тверь", "Tver"), ("magnitogorsk", "Магнитогорск", "Magnitogorsk"),
        ("ivanovo", "Иваново", "Ivanovo"), ("bryansk", "Брянск", "Bryansk"),
        ("belgorod", "Белгород", "Belgorod"), ("surgut", "Сургут", "Surgut"),
        ("vladimir", "Владимир", "Vladimir"), ("arkhangelsk", "Архангельск", "Arkhangelsk"),
        ("murmansk", "Мурманск", "Murmansk"), ("yakutsk", "Якутск", "Yakutsk"),
    ]),
    ("by", "Беларусь", "Belarus", &[
        ("minsk", "Минск", "Minsk"), ("gomel", "Гомель", "Gomel"),
        ("mogilev", "Могилёв", "Mogilev"), ("vitebsk", "Витебск", "Vitebsk"),
        ("grodno", "Гродно", "Grodno"), ("brest", "Брест", "Brest"),
        ("bobruisk", "Бобруйск", "Bobruisk"), ("baranovichi", "Барановичи", "Baranovichi"),
    ]),
    ("kz", "Казахстан", "Kazakhstan", &[
        ("almaty", "Алматы", "Almaty"), ("astana", "Астана", "Astana"),
        ("shymkent", "Шымкент", "Shymkent"), ("karaganda", "Караганда", "Karaganda"),
        ("aktobe", "Актобе", "Aktobe"), ("pavlodar", "Павлодар", "Pavlodar"),
        ("ust_kamenogorsk", "Усть-Каменогорск", "Oskemen"), ("atyrau", "Атырау", "Atyrau"),
        ("kostanay", "Костанай", "Kostanay"), ("aktau", "Актау", "Aktau"),
    ]),
    ("ua", "Украина", "Ukraine", &[
        ("kyiv", "Киев", "Kyiv"), ("kharkiv", "Харьков", "Kharkiv"),
        ("odesa", "Одесса", "Odesa"), ("dnipro", "Днепр", "Dnipro"),
        ("lviv", "Львов", "Lviv"), ("zaporizhzhia", "Запорожье", "Zaporizhzhia"),
        ("mykolaiv", "Николаев", "Mykolaiv"), ("vinnytsia", "Винница", "Vinnytsia"),
        ("poltava", "Полтава", "Poltava"), ("chernihiv", "Чернигов", "Chernihiv"),
    ]),
    ("uz", "Узбекистан", "Uzbekistan", &[
        ("tashkent", "Ташкент", "Tashkent"), ("samarkand", "Самарканд", "Samarkand"),
        ("bukhara", "Бухара", "Bukhara"), ("namangan", "Наманган", "Namangan"),
        ("andijan", "Андижан", "Andijan"), ("fergana", "Фергана", "Fergana"),
    ]),
    ("am", "Армения", "Armenia", &[
        ("yerevan", "Ереван", "Yerevan"), ("gyumri", "Гюмри", "Gyumri"),
        ("vanadzor", "Ванадзор", "Vanadzor"),
    ]),
    ("ge", "Грузия", "Georgia", &[
        ("tbilisi", "Тбилиси", "Tbilisi"), ("batumi", "Батуми", "Batumi"),
        ("kutaisi", "Кутаиси", "Kutaisi"), ("rustavi", "Рустави", "Rustavi"),
    ]),
    ("az", "Азербайджан", "Azerbaijan", &[
        ("baku", "Баку", "Baku"), ("ganja", "Гянджа", "Ganja"),
        ("sumqayit", "Сумгаит", "Sumqayit"),
    ]),
    ("kg", "Кыргызстан", "Kyrgyzstan", &[
        ("bishkek", "Бишкек", "Bishkek"), ("osh", "Ош", "Osh"),
        ("jalal_abad", "Джалал-Абад", "Jalal-Abad"),
    ]),
    ("md", "Молдова", "Moldova", &[
        ("chisinau", "Кишинёв", "Chisinau"), ("balti", "Бельцы", "Balti"),
        ("tiraspol", "Тирасполь", "Tiraspol"),
    ]),
    ("tj", "Таджикистан", "Tajikistan", &[
        ("dushanbe", "Душанбе", "Dushanbe"), ("khujand", "Худжанд", "Khujand"),
    ]),
    ("tm", "Туркменистан", "Turkmenistan", &[
        ("ashgabat", "Ашхабад", "Ashgabat"), ("turkmenabat", "Туркменабат", "Turkmenabat"),
    ]),
    ("de", "Германия", "Germany", &[
        ("berlin", "Берлин", "Berlin"), ("munich", "Мюнхен", "Munich"),
        ("hamburg", "Гамбург", "Hamburg"), ("frankfurt", "Франкфурт", "Frankfurt"),
        ("cologne", "Кёльн", "Cologne"), ("stuttgart", "Штутгарт", "Stuttgart"),
        ("dusseldorf", "Дюссельдорф", "Dusseldorf"), ("leipzig", "Лейпциг", "Leipzig"),
        ("dortmund", "Дортмунд", "Dortmund"), ("hanover", "Ганновер", "Hanover"),
        ("nuremberg", "Нюрнберг", "Nuremberg"), ("dresden", "Дрезден", "Dresden"),
    ]),
    ("fr", "Франция", "France", &[
        ("paris", "Париж", "Paris"), ("marseille", "Марсель", "Marseille"),
        ("lyon", "Лион", "Lyon"), ("toulouse", "Тулуза", "Toulouse"),
        ("nice", "Ницца", "Nice"), ("nantes", "Нант", "Nantes"),
        ("strasbourg", "Страсбург", "Strasbourg"), ("bordeaux", "Бордо", "Bordeaux"),
        ("lille", "Лилль", "Lille"),
    ]),
    ("gb", "Великобритания", "United Kingdom", &[
        ("london", "Лондон", "London"), ("manchester", "Манчестер", "Manchester"),
        ("birmingham", "Бирмингем", "Birmingham"), ("leeds", "Лидс", "Leeds"),
        ("glasgow", "Глазго", "Glasgow"), ("liverpool", "Ливерпуль", "Liverpool"),
        ("edinburgh", "Эдинбург", "Edinburgh"), ("bristol", "Бристоль", "Bristol"),
        ("belfast", "Белфаст", "Belfast"), ("cardiff", "Кардифф", "Cardiff"),
    ]),
    ("it", "Италия", "Italy", &[
        ("rome", "Рим", "Rome"), ("milan", "Милан", "Milan"),
        ("naples", "Неаполь", "Naples"), ("turin", "Турин", "Turin"),
        ("florence", "Флоренция", "Florence"), ("bologna", "Болонья", "Bologna"),
        ("venice", "Венеция", "Venice"), ("palermo", "Палермо", "Palermo"),
    ]),
    ("es", "Испания", "Spain", &[
        ("madrid", "Мадрид", "Madrid"), ("barcelona", "Барселона", "Barcelona"),
        ("valencia", "Валенсия", "Valencia"), ("seville", "Севилья", "Seville"),
        ("malaga", "Малага", "Malaga"), ("bilbao", "Бильбао", "Bilbao"),
        ("zaragoza", "Сарагоса", "Zaragoza"), ("alicante", "Аликанте", "Alicante"),
    ]),
    ("pl", "Польша", "Poland", &[
        ("warsaw", "Варшава", "Warsaw"), ("krakow", "Краков", "Krakow"),
        ("wroclaw", "Вроцлав", "Wroclaw"), ("gdansk", "Гданьск", "Gdansk"),
        ("poznan", "Познань", "Poznan"), ("lodz", "Лодзь", "Lodz"),
        ("katowice", "Катовице", "Katowice"),
    ]),
    ("nl", "Нидерланды", "Netherlands", &[
        ("amsterdam", "Амстердам", "Amsterdam"), ("rotterdam", "Роттердам", "Rotterdam"),
        ("the_hague", "Гаага", "The Hague"), ("utrecht", "Утрехт", "Utrecht"),
        ("eindhoven", "Эйндховен", "Eindhoven"),
    ]),
    ("be", "Бельгия", "Belgium", &[
        ("brussels", "Брюссель", "Brussels"), ("antwerp", "Антверпен", "Antwerp"),
        ("ghent", "Гент", "Ghent"), ("liege", "Льеж", "Liege"),
    ]),
    ("ch", "Швейцария", "Switzerland", &[
        ("zurich", "Цюрих", "Zurich"), ("geneva", "Женева", "Geneva"),
        ("basel", "Базель", "Basel"), ("bern", "Берн", "Bern"),
        ("lausanne", "Лозанна", "Lausanne"),
    ]),
    ("at", "Австрия", "Austria", &[
        ("vienna", "Вена", "Vienna"), ("graz", "Грац", "Graz"),
        ("linz", "Линц", "Linz"), ("salzburg", "Зальцбург", "Salzburg"),
    ]),
    ("cz", "Чехия", "Czechia", &[
        ("prague", "Прага", "Prague"), ("brno", "Брно", "Brno"),
        ("ostrava", "Острава", "Ostrava"), ("plzen", "Пльзень", "Plzen"),
    ]),
    ("sk", "Словакия", "Slovakia", &[
        ("bratislava", "Братислава", "Bratislava"), ("kosice", "Кошице", "Kosice"),
    ]),
    ("hu", "Венгрия", "Hungary", &[
        ("budapest", "Будапешт", "Budapest"), ("debrecen", "Дебрецен", "Debrecen"),
        ("szeged", "Сегед", "Szeged"),
    ]),
    ("ro", "Румыния", "Romania", &[
        ("bucharest", "Бухарест", "Bucharest"), ("cluj_napoca", "Клуж-Напока", "Cluj-Napoca"),
        ("timisoara", "Тимишоара", "Timisoara"), ("iasi", "Яссы", "Iasi"),
    ]),
    ("bg", "Болгария", "Bulgaria", &[
        ("sofia", "София", "Sofia"), ("plovdiv", "Пловдив", "Plovdiv"),
        ("varna", "Варна", "Varna"), ("burgas", "Бургас", "Burgas"),
    ]),
    ("rs", "Сербия", "Serbia", &[
        ("belgrade", "Белград", "Belgrade"), ("novi_sad", "Нови-Сад", "Novi Sad"),
        ("nis", "Ниш", "Nis"),
    ]),
    ("me", "Черногория", "Montenegro", &[
        ("podgorica", "Подгорица", "Podgorica"), ("budva", "Будва", "Budva"),
        ("bar", "Бар", "Bar"),
    ]),
    ("hr", "Хорватия", "Croatia", &[
        ("zagreb", "Загреб", "Zagreb"), ("split", "Сплит", "Split"),
        ("rijeka", "Риека", "Rijeka"),
    ]),
    ("si", "Словения", "Slovenia", &[
        ("ljubljana", "Любляна", "Ljubljana"), ("maribor", "Марибор", "Maribor"),
    ]),
    ("gr", "Греция", "Greece", &[
        ("athens", "Афины", "Athens"), ("thessaloniki", "Салоники", "Thessaloniki"),
        ("heraklion", "Ираклион", "Heraklion"),
    ]),
    ("cy", "Кипр", "Cyprus", &[
        ("limassol", "Лимасол", "Limassol"), ("nicosia", "Никосия", "Nicosia"),
        ("larnaca", "Ларнака", "Larnaca"), ("paphos", "Пафос", "Paphos"),
    ]),
    ("pt", "Португалия", "Portugal", &[
        ("lisbon", "Лиссабон", "Lisbon"), ("porto", "Порту", "Porto"),
        ("faro", "Фару", "Faro"),
    ]),
    ("se", "Швеция", "Sweden", &[
        ("stockholm", "Стокгольм", "Stockholm"), ("gothenburg", "Гётеборг", "Gothenburg"),
        ("malmo", "Мальмё", "Malmo"),
    ]),
    ("no", "Норвегия", "Norway", &[
        ("oslo", "Осло", "Oslo"), ("bergen", "Берген", "Bergen"),
        ("trondheim", "Тронхейм", "Trondheim"),
    ]),
    ("fi", "Финляндия", "Finland", &[
        ("helsinki", "Хельсинки", "Helsinki"), ("tampere", "Тампере", "Tampere"),
        ("turku", "Турку", "Turku"),
    ]),
    ("dk", "Дания", "Denmark", &[
        ("copenhagen", "Копенгаген", "Copenhagen"), ("aarhus", "Орхус", "Aarhus"),
    ]),
    ("ie", "Ирландия", "Ireland", &[
        ("dublin", "Дублин", "Dublin"), ("cork", "Корк", "Cork"),
        ("galway", "Голуэй", "Galway"),
    ]),
    ("ee", "Эстония", "Estonia", &[
        ("tallinn", "Таллин", "Tallinn"), ("tartu", "Тарту", "Tartu"),
        ("narva", "Нарва", "Narva"),
    ]),
    ("lv", "Латвия", "Latvia", &[
        ("riga", "Рига", "Riga"), ("daugavpils", "Даугавпилс", "Daugavpils"),
        ("liepaja", "Лиепая", "Liepaja"),
    ]),
    ("lt", "Литва", "Lithuania", &[
        ("vilnius", "Вильнюс", "Vilnius"), ("kaunas", "Каунас", "Kaunas"),
        ("klaipeda", "Клайпеда", "Klaipeda"),
    ]),
    ("tr", "Турция", "Turkey", &[
        ("istanbul", "Стамбул", "Istanbul"), ("ankara", "Анкара", "Ankara"),
        ("antalya", "Анталья", "Antalya"), ("izmir", "Измир", "Izmir"),
        ("alanya", "Аланья", "Alanya"), ("mersin", "Мерсин", "Mersin"),
    ]),
    ("il", "Израиль", "Israel", &[
        ("tel_aviv", "Тель-Авив", "Tel Aviv"), ("jerusalem", "Иерусалим", "Jerusalem"),
        ("haifa", "Хайфа", "Haifa"), ("netanya", "Нетания", "Netanya"),
    ]),
    ("ae", "ОАЭ", "UAE", &[
        ("dubai", "Дубай", "Dubai"), ("abu_dhabi", "Абу-Даби", "Abu Dhabi"),
        ("sharjah", "Шарджа", "Sharjah"),
    ]),
    ("sa", "Саудовская Аравия", "Saudi Arabia", &[
        ("riyadh", "Эр-Рияд", "Riyadh"), ("jeddah", "Джидда", "Jeddah"),
        ("dammam", "Даммам", "Dammam"),
    ]),
    ("qa", "Катар", "Qatar", &[("doha", "Доха", "Doha")]),
    ("eg", "Египет", "Egypt", &[
        ("cairo", "Каир", "Cairo"), ("alexandria", "Александрия", "Alexandria"),
        ("hurghada", "Хургада", "Hurghada"), ("sharm_el_sheikh", "Шарм-эш-Шейх", "Sharm El Sheikh"),
    ]),
    ("ma", "Марокко", "Morocco", &[
        ("casablanca", "Касабланка", "Casablanca"), ("rabat", "Рабат", "Rabat"),
        ("marrakesh", "Марракеш", "Marrakesh"),
    ]),
    ("za", "ЮАР", "South Africa", &[
        ("johannesburg", "Йоханнесбург", "Johannesburg"), ("cape_town", "Кейптаун", "Cape Town"),
        ("durban", "Дурбан", "Durban"),
    ]),
    ("ng", "Нигерия", "Nigeria", &[
        ("lagos", "Лагос", "Lagos"), ("abuja", "Абуджа", "Abuja"),
    ]),
    ("ke", "Кения", "Kenya", &[
        ("nairobi", "Найроби", "Nairobi"), ("mombasa", "Момбаса", "Mombasa"),
    ]),
    ("us", "США", "United States", &[
        ("new_york", "Нью-Йорк", "New York"), ("los_angeles", "Лос-Анджелес", "Los Angeles"),
        ("chicago", "Чикаго", "Chicago"), ("houston", "Хьюстон", "Houston"),
        ("miami", "Майами", "Miami"), ("san_francisco", "Сан-Франциско", "San Francisco"),
        ("seattle", "Сиэтл", "Seattle"), ("boston", "Бостон", "Boston"),
        ("austin", "Остин", "Austin"), ("denver", "Денвер", "Denver"),
        ("atlanta", "Атланта", "Atlanta"), ("dallas", "Даллас", "Dallas"),
        ("phoenix", "Финикс", "Phoenix"), ("washington", "Вашингтон", "Washington"),
        ("philadelphia", "Филадельфия", "Philadelphia"), ("san_diego", "Сан-Диего", "San Diego"),
    ]),
    ("ca", "Канада", "Canada", &[
        ("toronto", "Торонто", "Toronto"), ("vancouver", "Ванкувер", "Vancouver"),
        ("montreal", "Монреаль", "Montreal"), ("calgary", "Калгари", "Calgary"),
        ("ottawa", "Оттава", "Ottawa"), ("edmonton", "Эдмонтон", "Edmonton"),
    ]),
    ("mx", "Мексика", "Mexico", &[
        ("mexico_city", "Мехико", "Mexico City"), ("guadalajara", "Гвадалахара", "Guadalajara"),
        ("monterrey", "Монтеррей", "Monterrey"), ("cancun", "Канкун", "Cancun"),
    ]),
    ("br", "Бразилия", "Brazil", &[
        ("sao_paulo", "Сан-Паулу", "Sao Paulo"), ("rio_de_janeiro", "Рио-де-Жанейро", "Rio de Janeiro"),
        ("brasilia", "Бразилиа", "Brasilia"), ("curitiba", "Куритиба", "Curitiba"),
        ("belo_horizonte", "Белу-Оризонти", "Belo Horizonte"), ("florianopolis", "Флорианополис", "Florianopolis"),
    ]),
    ("ar", "Аргентина", "Argentina", &[
        ("buenos_aires", "Буэнос-Айрес", "Buenos Aires"), ("cordoba", "Кордова", "Cordoba"),
        ("rosario", "Росарио", "Rosario"), ("mendoza", "Мендоса", "Mendoza"),
    ]),
    ("cl", "Чили", "Chile", &[
        ("santiago", "Сантьяго", "Santiago"), ("valparaiso", "Вальпараисо", "Valparaiso"),
    ]),
    ("co", "Колумбия", "Colombia", &[
        ("bogota", "Богота", "Bogota"), ("medellin", "Медельин", "Medellin"),
        ("cali", "Кали", "Cali"), ("cartagena", "Картахена", "Cartagena"),
    ]),
    ("pe", "Перу", "Peru", &[
        ("lima", "Лима", "Lima"), ("cusco", "Куско", "Cusco"),
    ]),
    ("uy", "Уругвай", "Uruguay", &[("montevideo", "Монтевидео", "Montevideo")]),
    ("cn", "Китай", "China", &[
        ("beijing", "Пекин", "Beijing"), ("shanghai", "Шанхай", "Shanghai"),
        ("shenzhen", "Шэньчжэнь", "Shenzhen"), ("guangzhou", "Гуанчжоу", "Guangzhou"),
        ("chengdu", "Чэнду", "Chengdu"), ("hangzhou", "Ханчжоу", "Hangzhou"),
        ("hong_kong", "Гонконг", "Hong Kong"),
    ]),
    ("jp", "Япония", "Japan", &[
        ("tokyo", "Токио", "Tokyo"), ("osaka", "Осака", "Osaka"),
        ("kyoto", "Киото", "Kyoto"), ("yokohama", "Иокогама", "Yokohama"),
        ("sapporo", "Саппоро", "Sapporo"), ("fukuoka", "Фукуока", "Fukuoka"),
    ]),
    ("kr", "Южная Корея", "South Korea", &[
        ("seoul", "Сеул", "Seoul"), ("busan", "Пусан", "Busan"),
        ("incheon", "Инчхон", "Incheon"), ("daegu", "Тэгу", "Daegu"),
    ]),
    ("tw", "Тайвань", "Taiwan", &[
        ("taipei", "Тайбэй", "Taipei"), ("kaohsiung", "Гаосюн", "Kaohsiung"),
    ]),
    ("in", "Индия", "India", &[
        ("delhi", "Дели", "Delhi"), ("mumbai", "Мумбаи", "Mumbai"),
        ("bengaluru", "Бангалор", "Bengaluru"), ("hyderabad", "Хайдарабад", "Hyderabad"),
        ("chennai", "Ченнаи", "Chennai"), ("kolkata", "Калькутта", "Kolkata"),
        ("pune", "Пуна", "Pune"), ("goa", "Гоа", "Goa"),
    ]),
    ("th", "Таиланд", "Thailand", &[
        ("bangkok", "Бангкок", "Bangkok"), ("phuket", "Пхукет", "Phuket"),
        ("pattaya", "Паттайя", "Pattaya"), ("chiang_mai", "Чиангмай", "Chiang Mai"),
        ("samui", "Самуи", "Koh Samui"),
    ]),
    ("vn", "Вьетнам", "Vietnam", &[
        ("ho_chi_minh", "Хошимин", "Ho Chi Minh City"), ("hanoi", "Ханой", "Hanoi"),
        ("da_nang", "Дананг", "Da Nang"), ("nha_trang", "Нячанг", "Nha Trang"),
    ]),
    ("id", "Индонезия", "Indonesia", &[
        ("jakarta", "Джакарта", "Jakarta"), ("bali", "Бали", "Bali"),
        ("surabaya", "Сурабая", "Surabaya"), ("bandung", "Бандунг", "Bandung"),
    ]),
    ("my", "Малайзия", "Malaysia", &[
        ("kuala_lumpur", "Куала-Лумпур", "Kuala Lumpur"), ("penang", "Пенанг", "Penang"),
        ("johor_bahru", "Джохор-Бару", "Johor Bahru"),
    ]),
    ("sg", "Сингапур", "Singapore", &[("singapore", "Сингапур", "Singapore")]),
    ("ph", "Филиппины", "Philippines", &[
        ("manila", "Манила", "Manila"), ("cebu", "Себу", "Cebu"),
        ("davao", "Давао", "Davao"),
    ]),
    ("pk", "Пакистан", "Pakistan", &[
        ("karachi", "Карачи", "Karachi"), ("lahore", "Лахор", "Lahore"),
        ("islamabad", "Исламабад", "Islamabad"),
    ]),
    ("lk", "Шри-Ланка", "Sri Lanka", &[
        ("colombo", "Коломбо", "Colombo"), ("galle", "Галле", "Galle"),
    ]),
    ("au", "Австралия", "Australia", &[
        ("sydney", "Сидней", "Sydney"), ("melbourne", "Мельбурн", "Melbourne"),
        ("brisbane", "Брисбен", "Brisbane"), ("perth", "Перт", "Perth"),
        ("adelaide", "Аделаида", "Adelaide"),
    ]),
    ("nz", "Новая Зеландия", "New Zealand", &[
        ("auckland", "Окленд", "Auckland"), ("wellington", "Веллингтон", "Wellington"),
        ("christchurch", "Крайстчёрч", "Christchurch"),
    ]),
    ("is", "Исландия", "Iceland", &[("reykjavik", "Рейкьявик", "Reykjavik")]),
    ("lu", "Люксембург", "Luxembourg", &[("luxembourg", "Люксембург", "Luxembourg")]),
    ("mt", "Мальта", "Malta", &[("valletta", "Валлетта", "Valletta")]),
    ("al", "Албания", "Albania", &[("tirana", "Тирана", "Tirana")]),
    ("ba", "Босния и Герцеговина", "Bosnia and Herzegovina", &[("sarajevo", "Сараево", "Sarajevo")]),
    ("mk", "Северная Македония", "North Macedonia", &[("skopje", "Скопье", "Skopje")]),
    ("mn", "Монголия", "Mongolia", &[("ulaanbaatar", "Улан-Батор", "Ulaanbaatar")]),
    ("cr", "Коста-Рика", "Costa Rica", &[("san_jose", "Сан-Хосе", "San Jose")]),
    ("pa", "Панама", "Panama", &[("panama_city", "Панама", "Panama City")]),
    ("ec", "Эквадор", "Ecuador", &[("quito", "Кито", "Quito"), ("guayaquil", "Гуаякиль", "Guayaquil")]),
    ("bo", "Боливия", "Bolivia", &[("la_paz", "Ла-Пас", "La Paz")]),
    ("py", "Парагвай", "Paraguay", &[("asuncion", "Асунсьон", "Asuncion")]),
    ("do", "Доминикана", "Dominican Republic", &[("santo_domingo", "Санто-Доминго", "Santo Domingo")]),
    ("cu", "Куба", "Cuba", &[("havana", "Гавана", "Havana")]),
    ("jo", "Иордания", "Jordan", &[("amman", "Амман", "Amman")]),
    ("om", "Оман", "Oman", &[("muscat", "Маскат", "Muscat")]),
    ("bh", "Бахрейн", "Bahrain", &[("manama", "Манама", "Manama")]),
    ("kw", "Кувейт", "Kuwait", &[("kuwait_city", "Эль-Кувейт", "Kuwait City")]),
    ("tn", "Тунис", "Tunisia", &[("tunis", "Тунис", "Tunis")]),
    ("dz", "Алжир", "Algeria", &[("algiers", "Алжир", "Algiers")]),
    ("gh", "Гана", "Ghana", &[("accra", "Аккра", "Accra")]),
    ("et", "Эфиопия", "Ethiopia", &[("addis_ababa", "Аддис-Абеба", "Addis Ababa")]),
    ("tz", "Танзания", "Tanzania", &[("dar_es_salaam", "Дар-эс-Салам", "Dar es Salaam")]),
    ("kh", "Камбоджа", "Cambodia", &[("phnom_penh", "Пномпень", "Phnom Penh")]),
    ("la", "Лаос", "Laos", &[("vientiane", "Вьентьян", "Vientiane")]),
    ("np", "Непал", "Nepal", &[("kathmandu", "Катманду", "Kathmandu")]),
    ("bd", "Бангладеш", "Bangladesh", &[("dhaka", "Дакка", "Dhaka")]),
];
