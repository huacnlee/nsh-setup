; *** Inno Setup version 6.5.0+ Persian messages ***
;
; Written for NSH Setup. Corrections by native speakers are welcome:
;   https://github.com/huacnlee/nsh-setup/issues

[LangOptions]
LanguageName=فارسی
LanguageID=$0429
LanguageCodePage=1256
RightToLeft=yes

[Messages]

; *** Application titles
SetupAppTitle=نصب
SetupWindowTitle=نصب - %1
UninstallAppTitle=حذف نصب
UninstallAppFullTitle=حذف نصب %1

; *** Misc. common
InformationTitle=اطلاعات
ConfirmTitle=تأیید
ErrorTitle=خطا

; *** SetupLdr messages
SetupLdrStartupMessage=این برنامه %1 را نصب می‌کند. آیا می‌خواهید ادامه دهید؟
LdrCannotCreateTemp=ایجاد فایل موقت ممکن نیست. نصب متوقف شد
LdrCannotExecTemp=اجرای فایل در پوشهٔ موقت ممکن نیست. نصب متوقف شد
HelpTextNote=

; *** Startup error messages
LastErrorMessage=%1.%n%nخطای %2: %3
SetupFileMissing=فایل %1 در پوشهٔ نصب وجود ندارد. لطفاً مشکل را برطرف کنید یا نسخهٔ جدیدی از برنامه تهیه کنید.
SetupFileCorrupt=فایل‌های نصب خراب هستند. لطفاً نسخهٔ جدیدی از برنامه تهیه کنید.
SetupFileCorruptOrWrongVer=فایل‌های نصب خراب هستند یا با این نسخه از برنامهٔ نصب سازگار نیستند. لطفاً مشکل را برطرف کنید یا نسخهٔ جدیدی از برنامه تهیه کنید.
InvalidParameter=یک پارامتر نامعتبر در خط فرمان داده شده است:%n%n%1
SetupAlreadyRunning=برنامهٔ نصب هم‌اکنون در حال اجراست.
WindowsVersionNotSupported=این برنامه از نسخهٔ Windows رایانهٔ شما پشتیبانی نمی‌کند.
WindowsServicePackRequired=این برنامه به %1 Service Pack %2 یا بالاتر نیاز دارد.
NotOnThisPlatform=این برنامه روی %1 اجرا نمی‌شود.
OnlyOnThisPlatform=این برنامه باید روی %1 اجرا شود.
OnlyOnTheseArchitectures=این برنامه را فقط می‌توان روی نسخه‌هایی از Windows نصب کرد که برای این معماری‌های پردازنده طراحی شده‌اند:%n%n%1
WinVersionTooLowError=این برنامه به %1 نسخهٔ %2 یا بالاتر نیاز دارد.
WinVersionTooHighError=این برنامه را نمی‌توان روی %1 نسخهٔ %2 یا بالاتر نصب کرد.
AdminPrivilegesRequired=برای نصب این برنامه باید به‌عنوان مدیر سیستم وارد شده باشید.
; 'Power Users group' is an outdated term but should still be translated, not dropped or modernized
PowerUserPrivilegesRequired=برای نصب این برنامه باید به‌عنوان مدیر سیستم یا عضو گروه Power Users وارد شده باشید.
; 'instance' may also be translated as 'copy'
SetupAppRunningError=برنامهٔ نصب تشخیص داده است که %1 در حال اجراست.%n%nلطفاً اکنون همهٔ پنجره‌های آن را ببندید، سپس برای ادامه روی تأیید یا برای خروج روی لغو کلیک کنید.
UninstallAppRunningError=برنامهٔ حذف نصب تشخیص داده است که %1 در حال اجراست.%n%nلطفاً اکنون همهٔ پنجره‌های آن را ببندید، سپس برای ادامه روی تأیید یا برای خروج روی لغو کلیک کنید.

; *** Startup questions
PrivilegesRequiredOverrideTitle=انتخاب حالت نصب
PrivilegesRequiredOverrideInstruction=حالت نصب را انتخاب کنید
PrivilegesRequiredOverrideText1=%1 را می‌توان برای همهٔ کاربران (نیازمند دسترسی مدیر سیستم) یا فقط برای شما نصب کرد.
PrivilegesRequiredOverrideText2=%1 را می‌توان فقط برای شما یا برای همهٔ کاربران (نیازمند دسترسی مدیر سیستم) نصب کرد.
PrivilegesRequiredOverrideAllUsers=نصب برای &همهٔ کاربران
PrivilegesRequiredOverrideAllUsersRecommended=نصب برای &همهٔ کاربران (توصیه می‌شود)
PrivilegesRequiredOverrideCurrentUser=نصب &فقط برای من
PrivilegesRequiredOverrideCurrentUserRecommended=نصب &فقط برای من (توصیه می‌شود)

; *** Misc. errors
ErrorCreatingDir=برنامهٔ نصب نتوانست پوشهٔ "%1" را ایجاد کند
ErrorTooManyFilesInDir=ایجاد فایل در پوشهٔ "%1" ممکن نیست، زیرا فایل‌های بسیار زیادی در آن است

; *** Setup common messages
ExitSetupTitle=خروج از نصب
ExitSetupMessage=نصب کامل نشده است. اگر اکنون خارج شوید، برنامه نصب نخواهد شد.%n%nمی‌توانید در زمان دیگری برنامهٔ نصب را دوباره اجرا کنید تا نصب کامل شود.%n%nاز نصب خارج می‌شوید؟
AboutSetupMenuItem=&دربارهٔ برنامهٔ نصب...
AboutSetupTitle=دربارهٔ برنامهٔ نصب
AboutSetupMessage=%1 %2%n%3%n%nصفحهٔ اصلی %1:%n%4
AboutSetupNote=
TranslatorNote=

; *** Buttons
ButtonBack=< &قبلی
ButtonNext=&بعدی >
ButtonInstall=&نصب
ButtonOK=تأیید
ButtonCancel=لغو
ButtonYes=&بله
ButtonYesToAll=بله برای &همه
ButtonNo=&خیر
ButtonNoToAll=خ&یر برای همه
ButtonFinish=&پایان
ButtonBrowse=&مرور...
ButtonWizardBrowse=م&رور...
ButtonNewFolder=&ایجاد پوشهٔ جدید

; *** "Select Language" dialog messages
SelectLanguageTitle=انتخاب زبان نصب
SelectLanguageLabel=زبان مورد استفاده هنگام نصب را انتخاب کنید.

; *** Common wizard text
ClickNext=برای ادامه روی بعدی یا برای خروج از نصب روی لغو کلیک کنید.
BeveledLabel=
BrowseDialogTitle=مرور برای پوشه
BrowseDialogLabel=پوشه‌ای را از فهرست زیر انتخاب کنید، سپس روی تأیید کلیک کنید.
NewFolderName=پوشهٔ جدید

; *** "Welcome" wizard page
WelcomeLabel1=به راهنمای نصب [name] خوش آمدید
WelcomeLabel2=این برنامه [name/ver] را روی رایانهٔ شما نصب می‌کند.%n%nتوصیه می‌شود پیش از ادامه همهٔ برنامه‌های دیگر را ببندید.

; *** "Password" wizard page
WizardPassword=گذرواژه
PasswordLabel1=این نصب با گذرواژه محافظت شده است.
PasswordLabel3=لطفاً گذرواژه را وارد کنید، سپس برای ادامه روی بعدی کلیک کنید. گذرواژه به بزرگی و کوچکی حروف حساس است.
PasswordEditLabel=&گذرواژه:
IncorrectPassword=گذرواژه‌ای که وارد کردید درست نیست. لطفاً دوباره تلاش کنید.

; *** "License Agreement" wizard page
WizardLicense=توافق‌نامهٔ مجوز
LicenseLabel=لطفاً پیش از ادامه اطلاعات مهم زیر را بخوانید.
LicenseLabel3=لطفاً توافق‌نامهٔ مجوز زیر را بخوانید. پیش از ادامهٔ نصب باید شرایط این توافق‌نامه را بپذیرید.
LicenseAccepted=توافق‌نامه را می‌&پذیرم
LicenseNotAccepted=توافق‌نامه را &نمی‌پذیرم

; *** "Information" wizard pages
WizardInfoBefore=اطلاعات
InfoBeforeLabel=لطفاً پیش از ادامه اطلاعات مهم زیر را بخوانید.
InfoBeforeClickLabel=هنگامی که آمادهٔ ادامهٔ نصب بودید، روی بعدی کلیک کنید.
WizardInfoAfter=اطلاعات
InfoAfterLabel=لطفاً پیش از ادامه اطلاعات مهم زیر را بخوانید.
InfoAfterClickLabel=هنگامی که آمادهٔ ادامهٔ نصب بودید، روی بعدی کلیک کنید.

; *** "User Information" wizard page
WizardUserInfo=اطلاعات کاربر
UserInfoDesc=لطفاً اطلاعات خود را وارد کنید.
UserInfoName=نام &کاربر:
UserInfoOrg=&سازمان:
UserInfoSerial=&شماره سریال:
UserInfoNameRequired=باید یک نام وارد کنید.

; *** "Select Destination Location" wizard page
WizardSelectDir=انتخاب محل مقصد
SelectDirDesc=[name] در کجا نصب شود؟
SelectDirLabel3=برنامهٔ نصب [name] را در پوشهٔ زیر نصب می‌کند.
SelectDirBrowseLabel=برای ادامه روی بعدی کلیک کنید. اگر می‌خواهید پوشهٔ دیگری انتخاب کنید، روی مرور کلیک کنید.
DiskSpaceGBLabel=دست‌کم [gb] گیگابایت فضای خالی دیسک لازم است.
DiskSpaceMBLabel=دست‌کم [mb] مگابایت فضای خالی دیسک لازم است.
CannotInstallToNetworkDrive=برنامهٔ نصب نمی‌تواند روی درایو شبکه نصب کند.
CannotInstallToUNCPath=برنامهٔ نصب نمی‌تواند در مسیر UNC نصب کند.
InvalidPath=باید مسیر کامل را با حرف درایو وارد کنید؛ برای نمونه:%n%nC:\App%n%nیا یک مسیر UNC به این شکل:%n%n\\server\share
InvalidDrive=درایو یا اشتراک UNC انتخاب‌شده وجود ندارد یا در دسترس نیست. لطفاً مورد دیگری انتخاب کنید.
DiskSpaceWarningTitle=فضای دیسک کافی نیست
DiskSpaceWarning=برنامهٔ نصب دست‌کم به %1 کیلوبایت فضای خالی نیاز دارد، اما درایو انتخاب‌شده فقط %2 کیلوبایت فضای خالی دارد.%n%nآیا با این حال می‌خواهید ادامه دهید؟
DirNameTooLong=نام پوشه یا مسیر بیش از حد طولانی است.
InvalidDirName=نام پوشه معتبر نیست.
BadDirName32=نام پوشه نمی‌تواند هیچ‌یک از نویسه‌های زیر را داشته باشد:%n%n%1
DirExistsTitle=پوشه وجود دارد
DirExists=پوشهٔ:%n%n%1%n%nاز قبل وجود دارد. آیا با این حال می‌خواهید در آن پوشه نصب کنید؟
DirDoesntExistTitle=پوشه وجود ندارد
DirDoesntExist=پوشهٔ:%n%n%1%n%nوجود ندارد. آیا می‌خواهید این پوشه ایجاد شود؟

; *** "Select Components" wizard page
WizardSelectComponents=انتخاب اجزا
SelectComponentsDesc=کدام اجزا نصب شوند؟
SelectComponentsLabel2=اجزایی را که می‌خواهید نصب شوند انتخاب کنید؛ انتخاب اجزایی را که نمی‌خواهید نصب شوند بردارید. هنگامی که آمادهٔ ادامه بودید، روی بعدی کلیک کنید.
; don't translate 'Full' as 'Normal' or 'Default'
FullInstallation=نصب کامل
; don't translate 'Compact' as 'Minimal' or 'Default'
CompactInstallation=نصب فشرده
CustomInstallation=نصب سفارشی
NoUninstallWarningTitle=اجزا وجود دارند
NoUninstallWarning=برنامهٔ نصب تشخیص داده است که اجزای زیر از قبل روی رایانهٔ شما نصب شده‌اند:%n%n%1%n%nبرداشتن انتخاب این اجزا آن‌ها را حذف نصب نمی‌کند.%n%nآیا با این حال می‌خواهید ادامه دهید؟
ComponentSize1=%1 کیلوبایت
ComponentSize2=%1 مگابایت
ComponentsDiskSpaceGBLabel=انتخاب کنونی دست‌کم به [gb] گیگابایت فضای دیسک نیاز دارد.
ComponentsDiskSpaceMBLabel=انتخاب کنونی دست‌کم به [mb] مگابایت فضای دیسک نیاز دارد.

; *** "Select Additional Tasks" wizard page
WizardSelectTasks=انتخاب کارهای اضافی
SelectTasksDesc=کدام کارهای اضافی انجام شوند؟
SelectTasksLabel2=کارهای اضافی را که می‌خواهید برنامهٔ نصب هنگام نصب [name] انجام دهد انتخاب کنید، سپس روی بعدی کلیک کنید.

; *** "Select Start Menu Folder" wizard page
WizardSelectProgramGroup=انتخاب پوشهٔ منوی شروع
SelectStartMenuFolderDesc=برنامهٔ نصب میان‌برهای برنامه را در کجا قرار دهد؟
SelectStartMenuFolderLabel3=برنامهٔ نصب میان‌برهای برنامه را در پوشهٔ زیر در منوی شروع ایجاد می‌کند.
SelectStartMenuFolderBrowseLabel=برای ادامه روی بعدی کلیک کنید. اگر می‌خواهید پوشهٔ دیگری انتخاب کنید، روی مرور کلیک کنید.
MustEnterGroupName=باید نام پوشه را وارد کنید.
GroupNameTooLong=نام پوشه یا مسیر بیش از حد طولانی است.
InvalidGroupName=نام پوشه معتبر نیست.
BadGroupName=نام پوشه نمی‌تواند هیچ‌یک از نویسه‌های زیر را داشته باشد:%n%n%1
NoProgramGroupCheck2=پوشهٔ منوی شروع &ایجاد نشود

; *** "Ready to Install" wizard page
WizardReady=آمادهٔ نصب
ReadyLabel1=برنامهٔ نصب اکنون آماده است نصب [name] را روی رایانهٔ شما آغاز کند.
ReadyLabel2a=برای ادامهٔ نصب روی نصب کلیک کنید، یا اگر می‌خواهید تنظیمات را بازبینی کنید یا تغییر دهید روی قبلی کلیک کنید.
ReadyLabel2b=برای ادامهٔ نصب روی نصب کلیک کنید.
ReadyMemoUserInfo=اطلاعات کاربر:
ReadyMemoDir=محل مقصد:
ReadyMemoType=نوع نصب:
ReadyMemoComponents=اجزای انتخاب‌شده:
ReadyMemoGroup=پوشهٔ منوی شروع:
ReadyMemoTasks=کارهای اضافی:

; *** TDownloadWizardPage wizard page and DownloadTemporaryFile
DownloadingLabel2=در حال دانلود فایل‌ها...
ButtonStopDownload=&توقف دانلود
StopDownload=آیا مطمئن هستید که می‌خواهید دانلود را متوقف کنید؟
ErrorDownloadAborted=دانلود متوقف شد
ErrorDownloadFailed=دانلود ناموفق بود: %1 %2
ErrorDownloadSizeFailed=دریافت اندازه ناموفق بود: %1 %2
ErrorProgress=پیشرفت نامعتبر: %1 از %2
ErrorFileSize=اندازهٔ فایل نامعتبر است: اندازهٔ مورد انتظار %1، اندازهٔ یافت‌شده %2

; *** TExtractionWizardPage wizard page and ExtractArchive
ExtractingLabel=در حال استخراج فایل‌ها...
ButtonStopExtraction=&توقف استخراج
StopExtraction=آیا مطمئن هستید که می‌خواهید استخراج را متوقف کنید؟
ErrorExtractionAborted=استخراج متوقف شد
ErrorExtractionFailed=استخراج ناموفق بود: %1

; *** Archive extraction failure details
ArchiveIncorrectPassword=گذرواژه درست نیست
ArchiveIsCorrupted=بایگانی خراب است
ArchiveUnsupportedFormat=قالب بایگانی پشتیبانی نمی‌شود

; *** "Preparing to Install" wizard page
WizardPreparing=آماده‌سازی برای نصب
PreparingDesc=برنامهٔ نصب در حال آماده شدن برای نصب [name] روی رایانهٔ شماست.
PreviousInstallNotCompleted=نصب/حذف یک برنامهٔ قبلی کامل نشده است. برای تکمیل آن نصب باید رایانه را دوباره راه‌اندازی کنید.%n%nپس از راه‌اندازی دوبارهٔ رایانه، برنامهٔ نصب را دوباره اجرا کنید تا نصب [name] کامل شود.
CannotContinue=برنامهٔ نصب نمی‌تواند ادامه دهد. لطفاً برای خروج روی لغو کلیک کنید.
ApplicationsFound=برنامه‌های زیر از فایل‌هایی استفاده می‌کنند که برنامهٔ نصب باید آن‌ها را به‌روزرسانی کند. توصیه می‌شود اجازه دهید برنامهٔ نصب این برنامه‌ها را به‌طور خودکار ببندد.
ApplicationsFound2=برنامه‌های زیر از فایل‌هایی استفاده می‌کنند که برنامهٔ نصب باید آن‌ها را به‌روزرسانی کند. توصیه می‌شود اجازه دهید برنامهٔ نصب این برنامه‌ها را به‌طور خودکار ببندد. پس از تکمیل نصب، برنامهٔ نصب تلاش می‌کند این برنامه‌ها را دوباره راه‌اندازی کند.
CloseApplications=برنامه‌ها به‌طور &خودکار بسته شوند
DontCloseApplications=برنامه‌ها بسته &نشوند
ErrorCloseApplications=برنامهٔ نصب نتوانست همهٔ برنامه‌ها را به‌طور خودکار ببندد. توصیه می‌شود پیش از ادامه همهٔ برنامه‌هایی را که از فایل‌های نیازمند به‌روزرسانی استفاده می‌کنند ببندید.
PrepareToInstallNeedsRestart=برنامهٔ نصب باید رایانهٔ شما را دوباره راه‌اندازی کند. پس از راه‌اندازی دوبارهٔ رایانه، برنامهٔ نصب را دوباره اجرا کنید تا نصب [name] کامل شود.%n%nآیا می‌خواهید اکنون دوباره راه‌اندازی شود؟

; *** "Installing" wizard page
WizardInstalling=در حال نصب
InstallingLabel=لطفاً تا پایان نصب [name] روی رایانهٔ شما منتظر بمانید.

; *** "Setup Completed" wizard page
FinishedHeadingLabel=تکمیل راهنمای نصب [name]
FinishedLabelNoIcons=برنامهٔ نصب [name] را روی رایانهٔ شما نصب کرد.
FinishedLabel=برنامهٔ نصب [name] را روی رایانهٔ شما نصب کرد. با انتخاب میان‌برهای نصب‌شده می‌توانید برنامه را اجرا کنید.
ClickFinish=برای خروج از نصب روی پایان کلیک کنید.
FinishedRestartLabel=برای تکمیل نصب [name]، برنامهٔ نصب باید رایانهٔ شما را دوباره راه‌اندازی کند. آیا می‌خواهید اکنون دوباره راه‌اندازی شود؟
FinishedRestartMessage=برای تکمیل نصب [name]، برنامهٔ نصب باید رایانهٔ شما را دوباره راه‌اندازی کند.%n%nآیا می‌خواهید اکنون دوباره راه‌اندازی شود؟
ShowReadmeCheck=بله، می‌خواهم فایل README را ببینم
YesRadio=&بله، رایانه اکنون دوباره راه‌اندازی شود
NoRadio=&خیر، رایانه را بعداً دوباره راه‌اندازی می‌کنم
; used for example as 'Run MyProg.exe'
RunEntryExec=اجرای %1
; used for example as 'View Readme.txt'
RunEntryShellExec=مشاهدهٔ %1

; *** "Setup Needs the Next Disk" stuff
ChangeDiskTitle=برنامهٔ نصب به دیسک بعدی نیاز دارد
SelectDiskLabel2=لطفاً دیسک %1 را وارد کنید و روی تأیید کلیک کنید.%n%nاگر فایل‌های این دیسک در پوشه‌ای غیر از پوشهٔ نمایش‌داده‌شده در زیر است، مسیر درست را وارد کنید یا روی مرور کلیک کنید.
PathLabel=م&سیر:
FileNotInDir2=فایل "%1" در "%2" یافت نشد. لطفاً دیسک درست را وارد کنید یا پوشهٔ دیگری انتخاب کنید.
SelectDirectoryLabel=لطفاً محل دیسک بعدی را مشخص کنید.

; *** Installation phase messages
SetupAborted=نصب کامل نشد.%n%nلطفاً مشکل را برطرف کنید و برنامهٔ نصب را دوباره اجرا کنید.
AbortRetryIgnoreSelectAction=عملی را انتخاب کنید
AbortRetryIgnoreRetry=&تلاش دوباره
AbortRetryIgnoreIgnore=&چشم‌پوشی از خطا و ادامه
AbortRetryIgnoreCancel=لغو نصب
RetryCancelSelectAction=عملی را انتخاب کنید
RetryCancelRetry=&تلاش دوباره
RetryCancelCancel=لغو

; *** Installation status messages
StatusClosingApplications=در حال بستن برنامه‌ها...
StatusCreateDirs=در حال ایجاد پوشه‌ها...
StatusExtractFiles=در حال استخراج فایل‌ها...
StatusDownloadFiles=در حال دانلود فایل‌ها...
StatusCreateIcons=در حال ایجاد میان‌برها...
StatusCreateIniEntries=در حال ایجاد ورودی‌های INI...
StatusCreateRegistryEntries=در حال ایجاد ورودی‌های رجیستری...
StatusRegisterFiles=در حال ثبت فایل‌ها...
StatusSavingUninstall=در حال ذخیرهٔ اطلاعات حذف نصب...
StatusRunProgram=در حال پایان دادن به نصب...
StatusRestartingApplications=در حال راه‌اندازی دوبارهٔ برنامه‌ها...
StatusRollback=در حال بازگرداندن تغییرات...

; *** Misc. errors
ErrorInternal2=خطای داخلی: %1
ErrorFunctionFailedNoCode=%1 ناموفق بود
ErrorFunctionFailed=%1 ناموفق بود؛ کد %2
ErrorFunctionFailedWithMessage=%1 ناموفق بود؛ کد %2.%n%3
ErrorExecutingProgram=اجرای فایل ممکن نیست:%n%1

; *** Registry errors
ErrorRegOpenKey=خطا در باز کردن کلید رجیستری:%n%1\%2
ErrorRegCreateKey=خطا در ایجاد کلید رجیستری:%n%1\%2
ErrorRegWriteKey=خطا در نوشتن در کلید رجیستری:%n%1\%2

; *** INI errors
ErrorIniEntry=خطا در ایجاد ورودی INI در فایل "%1".

; *** File copying errors
FileAbortRetryIgnoreSkipNotRecommended=&رد کردن این فایل (توصیه نمی‌شود)
FileAbortRetryIgnoreIgnoreNotRecommended=&چشم‌پوشی از خطا و ادامه (توصیه نمی‌شود)
SourceIsCorrupted=فایل مبدأ خراب است
SourceDoesntExist=فایل مبدأ "%1" وجود ندارد
SourceVerificationFailed=تأیید صحت فایل مبدأ ناموفق بود: %1
VerificationSignatureDoesntExist=فایل امضای "%1" وجود ندارد
VerificationSignatureInvalid=فایل امضای "%1" نامعتبر است
VerificationKeyNotFound=فایل امضای "%1" از کلیدی ناشناخته استفاده می‌کند
VerificationFileNameIncorrect=نام فایل درست نیست
VerificationFileTagIncorrect=برچسب فایل درست نیست
VerificationFileSizeIncorrect=اندازهٔ فایل درست نیست
VerificationFileHashIncorrect=هش فایل درست نیست
ExistingFileReadOnly2=فایل موجود جایگزین نشد، زیرا فقط‌خواندنی است.
ExistingFileReadOnlyRetry=&حذف ویژگی فقط‌خواندنی و تلاش دوباره
ExistingFileReadOnlyKeepExisting=&نگه داشتن فایل موجود
ErrorReadingExistingDest=هنگام خواندن فایل موجود خطایی رخ داد:
FileExistsSelectAction=عملی را انتخاب کنید
FileExists2=این فایل از قبل وجود دارد.
FileExistsOverwriteExisting=&بازنویسی فایل موجود
FileExistsKeepExisting=&نگه داشتن فایل موجود
FileExistsOverwriteOrKeepAll=ان&جام همین کار برای تداخل‌های بعدی
ExistingFileNewerSelectAction=عملی را انتخاب کنید
ExistingFileNewer2=فایل موجود جدیدتر از فایلی است که برنامهٔ نصب می‌خواهد نصب کند.
ExistingFileNewerOverwriteExisting=&بازنویسی فایل موجود
ExistingFileNewerKeepExisting=&نگه داشتن فایل موجود (توصیه می‌شود)
ExistingFileNewerOverwriteOrKeepAll=ان&جام همین کار برای تداخل‌های بعدی
ErrorChangingAttr=هنگام تغییر ویژگی‌های فایل موجود خطایی رخ داد:
ErrorCreatingTemp=هنگام ایجاد فایل در پوشهٔ مقصد خطایی رخ داد:
ErrorReadingSource=هنگام خواندن فایل مبدأ خطایی رخ داد:
ErrorCopying=هنگام کپی کردن فایل خطایی رخ داد:
ErrorDownloading=هنگام دانلود فایل خطایی رخ داد:
ErrorExtracting=هنگام استخراج بایگانی خطایی رخ داد:
ErrorReplacingExistingFile=هنگام جایگزینی فایل موجود خطایی رخ داد:
; 'RestartReplace' is an internal name, you may keep it as is
ErrorRestartReplace=RestartReplace ناموفق بود:
ErrorRenamingTemp=هنگام تغییر نام فایل در پوشهٔ مقصد خطایی رخ داد:
ErrorRegisterServer=ثبت DLL/OCX ممکن نیست: %1
ErrorRegSvr32Failed=RegSvr32 با کد خروج %1 ناموفق بود
ErrorRegisterTypeLib=ثبت کتابخانهٔ نوع ممکن نیست: %1

; *** Uninstall display name markings
; used for example as 'My Program (32-bit)'
UninstallDisplayNameMark=%1 (%2)
; used for example as 'My Program (32-bit, All users)'
UninstallDisplayNameMarks=%1 (%2، %3)
UninstallDisplayNameMark32Bit=۳۲ بیتی
UninstallDisplayNameMark64Bit=۶۴ بیتی
UninstallDisplayNameMarkAllUsers=همهٔ کاربران
UninstallDisplayNameMarkCurrentUser=کاربر کنونی

; *** Post-installation errors
ErrorOpeningReadme=هنگام باز کردن فایل README خطایی رخ داد.
ErrorRestartingComputer=برنامهٔ نصب نتوانست رایانه را دوباره راه‌اندازی کند. لطفاً خودتان این کار را انجام دهید.

; *** Uninstaller messages
UninstallNotFound=فایل "%1" وجود ندارد. حذف نصب ممکن نیست.
UninstallOpenError=فایل "%1" باز نشد. حذف نصب ممکن نیست
UninstallUnsupportedVer=قالب فایل گزارش حذف نصب "%1" برای این نسخه از برنامهٔ حذف نصب شناخته‌شده نیست. حذف نصب ممکن نیست
UninstallUnknownEntry=ورودی ناشناخته‌ای (%1) در گزارش حذف نصب یافت شد
ConfirmUninstall=آیا مطمئن هستید که می‌خواهید %1 و همهٔ اجزای آن را به‌طور کامل حذف کنید؟
UninstallOnlyOnWin64=این نصب را فقط می‌توان روی Windows ۶۴ بیتی حذف کرد.
OnlyAdminCanUninstall=این نصب را فقط کاربری با دسترسی مدیر سیستم می‌تواند حذف کند.
UninstallStatusLabel=لطفاً تا پایان حذف %1 از رایانهٔ شما منتظر بمانید.
UninstalledAll=%1 با موفقیت از رایانهٔ شما حذف شد.
UninstalledMost=حذف نصب %1 کامل شد.%n%nبرخی موارد حذف نشدند. می‌توانید آن‌ها را خودتان حذف کنید.
UninstalledAndNeedsRestart=برای تکمیل حذف نصب %1، رایانهٔ شما باید دوباره راه‌اندازی شود.%n%nآیا می‌خواهید اکنون دوباره راه‌اندازی شود؟
UninstallDataCorrupted=فایل "%1" خراب است. حذف نصب ممکن نیست

; *** Uninstallation phase messages
ConfirmDeleteSharedFileTitle=فایل مشترک حذف شود؟
ConfirmDeleteSharedFile2=سیستم نشان می‌دهد که هیچ برنامه‌ای دیگر از فایل مشترک زیر استفاده نمی‌کند. آیا می‌خواهید برنامهٔ حذف نصب این فایل مشترک را حذف کند؟%n%nاگر برنامه‌ای هنوز از این فایل استفاده کند و فایل حذف شود، ممکن است آن برنامه درست کار نکند. اگر مطمئن نیستید، خیر را انتخاب کنید. باقی ماندن این فایل در سیستم هیچ آسیبی نمی‌رساند.
SharedFileNameLabel=نام فایل:
SharedFileLocationLabel=محل:
WizardUninstalling=وضعیت حذف نصب
StatusUninstalling=در حال حذف نصب %1...

; *** Shutdown block reasons
ShutdownBlockReasonInstallingApp=در حال نصب %1.
ShutdownBlockReasonUninstallingApp=در حال حذف نصب %1.

; The custom messages below aren't used by Setup itself, but if you make
; use of them in your scripts, you'll want to translate them.

[CustomMessages]

NameAndVersion=%1 نسخهٔ %2
AdditionalIcons=میان‌برهای اضافی:
CreateDesktopIcon=ایجاد میان‌بر روی &دسکتاپ
CreateQuickLaunchIcon=ایجاد میان‌بر در &Quick Launch
ProgramOnTheWeb=%1 در وب
UninstallProgram=حذف نصب %1
LaunchProgram=اجرای %1
AssocFileExtension=&مرتبط کردن %1 با پسوند فایل %2
AssocingFileExtension=در حال مرتبط کردن %1 با پسوند فایل %2...
AutoStartProgramGroupDescription=راه‌اندازی:
AutoStartProgram=اجرای خودکار %1
AddonHostProgramNotFound=%1 در پوشه‌ای که انتخاب کردید یافت نشد.%n%nآیا با این حال می‌خواهید ادامه دهید؟
