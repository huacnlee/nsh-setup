; *** Inno Setup version 6.5.0+ Hindi messages ***
;
; Written for NSH Setup. Corrections by native speakers are welcome:
;   https://github.com/huacnlee/nsh-setup/issues

[LangOptions]
LanguageName=हिन्दी
LanguageID=$0439
LanguageCodePage=0

[Messages]

; *** Application titles
SetupAppTitle=सेटअप
SetupWindowTitle=सेटअप - %1
UninstallAppTitle=अनइंस्टॉल
UninstallAppFullTitle=%1 अनइंस्टॉल

; *** Misc. common
InformationTitle=जानकारी
ConfirmTitle=पुष्टि करें
ErrorTitle=त्रुटि

; *** SetupLdr messages
SetupLdrStartupMessage=यह %1 को इंस्टॉल करेगा। क्या आप जारी रखना चाहते हैं?
LdrCannotCreateTemp=अस्थायी फ़ाइल नहीं बनाई जा सकी। सेटअप रोक दिया गया
LdrCannotExecTemp=अस्थायी निर्देशिका में फ़ाइल नहीं चलाई जा सकी। सेटअप रोक दिया गया
HelpTextNote=

; *** Startup error messages
LastErrorMessage=%1.%n%nत्रुटि %2: %3
SetupFileMissing=इंस्टॉलेशन निर्देशिका में फ़ाइल %1 मौजूद नहीं है। कृपया समस्या ठीक करें या प्रोग्राम की नई प्रति प्राप्त करें।
SetupFileCorrupt=सेटअप फ़ाइलें दूषित हैं। कृपया प्रोग्राम की नई प्रति प्राप्त करें।
SetupFileCorruptOrWrongVer=सेटअप फ़ाइलें दूषित हैं, या सेटअप के इस संस्करण के साथ संगत नहीं हैं। कृपया समस्या ठीक करें या प्रोग्राम की नई प्रति प्राप्त करें।
InvalidParameter=कमांड लाइन पर एक अमान्य पैरामीटर दिया गया:%n%n%1
SetupAlreadyRunning=सेटअप पहले से चल रहा है।
WindowsVersionNotSupported=यह प्रोग्राम आपके कंप्यूटर पर चल रहे Windows के संस्करण का समर्थन नहीं करता।
WindowsServicePackRequired=इस प्रोग्राम के लिए %1 Service Pack %2 या बाद का संस्करण आवश्यक है।
NotOnThisPlatform=यह प्रोग्राम %1 पर नहीं चलेगा।
OnlyOnThisPlatform=यह प्रोग्राम %1 पर ही चलाया जाना चाहिए।
OnlyOnTheseArchitectures=यह प्रोग्राम केवल Windows के उन संस्करणों पर इंस्टॉल किया जा सकता है जो इन प्रोसेसर आर्किटेक्चर के लिए बनाए गए हैं:%n%n%1
WinVersionTooLowError=इस प्रोग्राम के लिए %1 संस्करण %2 या बाद का संस्करण आवश्यक है।
WinVersionTooHighError=यह प्रोग्राम %1 संस्करण %2 या बाद के संस्करण पर इंस्टॉल नहीं किया जा सकता।
AdminPrivilegesRequired=इस प्रोग्राम को इंस्टॉल करते समय आपको व्यवस्थापक के रूप में लॉग इन होना चाहिए।
; 'Power Users group' is an outdated term but should still be translated, not dropped or modernized
PowerUserPrivilegesRequired=इस प्रोग्राम को इंस्टॉल करते समय आपको व्यवस्थापक या Power Users समूह के सदस्य के रूप में लॉग इन होना चाहिए।
; 'instance' may also be translated as 'copy'
SetupAppRunningError=सेटअप को पता चला है कि %1 अभी चल रहा है।%n%nकृपया इसकी सभी विंडो अभी बंद करें, फिर जारी रखने के लिए ठीक या बाहर निकलने के लिए रद्द करें पर क्लिक करें।
UninstallAppRunningError=अनइंस्टॉल को पता चला है कि %1 अभी चल रहा है।%n%nकृपया इसकी सभी विंडो अभी बंद करें, फिर जारी रखने के लिए ठीक या बाहर निकलने के लिए रद्द करें पर क्लिक करें।

; *** Startup questions
PrivilegesRequiredOverrideTitle=सेटअप इंस्टॉल मोड चुनें
PrivilegesRequiredOverrideInstruction=इंस्टॉल मोड चुनें
PrivilegesRequiredOverrideText1=%1 को सभी उपयोगकर्ताओं के लिए (व्यवस्थापकीय अधिकार आवश्यक हैं), या केवल आपके लिए इंस्टॉल किया जा सकता है।
PrivilegesRequiredOverrideText2=%1 को केवल आपके लिए, या सभी उपयोगकर्ताओं के लिए (व्यवस्थापकीय अधिकार आवश्यक हैं) इंस्टॉल किया जा सकता है।
PrivilegesRequiredOverrideAllUsers=सभी उपयोगकर्ताओं के लिए इंस्टॉल करें(&A)
PrivilegesRequiredOverrideAllUsersRecommended=सभी उपयोगकर्ताओं के लिए इंस्टॉल करें (अनुशंसित)(&A)
PrivilegesRequiredOverrideCurrentUser=केवल मेरे लिए इंस्टॉल करें(&M)
PrivilegesRequiredOverrideCurrentUserRecommended=केवल मेरे लिए इंस्टॉल करें (अनुशंसित)(&M)

; *** Misc. errors
ErrorCreatingDir=सेटअप निर्देशिका "%1" नहीं बना सका
ErrorTooManyFilesInDir=निर्देशिका "%1" में फ़ाइल नहीं बनाई जा सकी क्योंकि उसमें बहुत अधिक फ़ाइलें हैं

; *** Setup common messages
ExitSetupTitle=सेटअप से बाहर निकलें
ExitSetupMessage=सेटअप पूरा नहीं हुआ है। यदि आप अभी बाहर निकलते हैं, तो प्रोग्राम इंस्टॉल नहीं होगा।%n%nइंस्टॉलेशन पूरा करने के लिए आप किसी और समय सेटअप फिर से चला सकते हैं।%n%nसेटअप से बाहर निकलें?
AboutSetupMenuItem=सेटअप के बारे में(&A)...
AboutSetupTitle=सेटअप के बारे में
AboutSetupMessage=%1 %2%n%3%n%n%1 मुख पृष्ठ:%n%4
AboutSetupNote=
TranslatorNote=

; *** Buttons
ButtonBack=< पीछे(&B)
ButtonNext=आगे(&N) >
ButtonInstall=इंस्टॉल करें(&I)
ButtonOK=ठीक
ButtonCancel=रद्द करें
ButtonYes=हाँ(&Y)
ButtonYesToAll=सभी के लिए हाँ(&A)
ButtonNo=नहीं(&N)
ButtonNoToAll=सभी के लिए नहीं(&O)
ButtonFinish=समाप्त करें(&F)
ButtonBrowse=ब्राउज़ करें(&B)...
ButtonWizardBrowse=ब्राउज़ करें(&R)...
ButtonNewFolder=नया फ़ोल्डर बनाएँ(&M)

; *** "Select Language" dialog messages
SelectLanguageTitle=सेटअप की भाषा चुनें
SelectLanguageLabel=इंस्टॉलेशन के दौरान उपयोग की जाने वाली भाषा चुनें।

; *** Common wizard text
ClickNext=जारी रखने के लिए आगे पर, या सेटअप से बाहर निकलने के लिए रद्द करें पर क्लिक करें।
BeveledLabel=
BrowseDialogTitle=फ़ोल्डर ब्राउज़ करें
BrowseDialogLabel=नीचे दी गई सूची में से एक फ़ोल्डर चुनें, फिर ठीक पर क्लिक करें।
NewFolderName=नया फ़ोल्डर

; *** "Welcome" wizard page
WelcomeLabel1=[name] सेटअप विज़ार्ड में आपका स्वागत है
WelcomeLabel2=यह आपके कंप्यूटर पर [name/ver] इंस्टॉल करेगा।%n%nअनुशंसा की जाती है कि जारी रखने से पहले आप अन्य सभी एप्लिकेशन बंद कर दें।

; *** "Password" wizard page
WizardPassword=पासवर्ड
PasswordLabel1=यह इंस्टॉलेशन पासवर्ड से सुरक्षित है।
PasswordLabel3=कृपया पासवर्ड दें, फिर जारी रखने के लिए आगे पर क्लिक करें। पासवर्ड में छोटे और बड़े अक्षर अलग माने जाते हैं।
PasswordEditLabel=पासवर्ड(&P):
IncorrectPassword=आपका दर्ज किया गया पासवर्ड सही नहीं है। कृपया फिर से प्रयास करें।

; *** "License Agreement" wizard page
WizardLicense=लाइसेंस अनुबंध
LicenseLabel=जारी रखने से पहले कृपया निम्न महत्वपूर्ण जानकारी पढ़ें।
LicenseLabel3=कृपया निम्न लाइसेंस अनुबंध पढ़ें। इंस्टॉलेशन जारी रखने से पहले आपको इस अनुबंध की शर्तें स्वीकार करनी होंगी।
LicenseAccepted=मैं अनुबंध स्वीकार करता/करती हूँ(&A)
LicenseNotAccepted=मैं अनुबंध स्वीकार नहीं करता/करती हूँ(&D)

; *** "Information" wizard pages
WizardInfoBefore=जानकारी
InfoBeforeLabel=जारी रखने से पहले कृपया निम्न महत्वपूर्ण जानकारी पढ़ें।
InfoBeforeClickLabel=जब आप सेटअप जारी रखने के लिए तैयार हों, तो आगे पर क्लिक करें।
WizardInfoAfter=जानकारी
InfoAfterLabel=जारी रखने से पहले कृपया निम्न महत्वपूर्ण जानकारी पढ़ें।
InfoAfterClickLabel=जब आप सेटअप जारी रखने के लिए तैयार हों, तो आगे पर क्लिक करें।

; *** "User Information" wizard page
WizardUserInfo=उपयोगकर्ता जानकारी
UserInfoDesc=कृपया अपनी जानकारी दर्ज करें।
UserInfoName=उपयोगकर्ता नाम(&U):
UserInfoOrg=संगठन(&O):
UserInfoSerial=सीरियल नंबर(&S):
UserInfoNameRequired=आपको एक नाम दर्ज करना होगा।

; *** "Select Destination Location" wizard page
WizardSelectDir=गंतव्य स्थान चुनें
SelectDirDesc=[name] को कहाँ इंस्टॉल किया जाना चाहिए?
SelectDirLabel3=सेटअप [name] को निम्न फ़ोल्डर में इंस्टॉल करेगा।
SelectDirBrowseLabel=जारी रखने के लिए आगे पर क्लिक करें। यदि आप कोई दूसरा फ़ोल्डर चुनना चाहते हैं, तो ब्राउज़ करें पर क्लिक करें।
DiskSpaceGBLabel=कम से कम [gb] GB खाली डिस्क स्थान आवश्यक है।
DiskSpaceMBLabel=कम से कम [mb] MB खाली डिस्क स्थान आवश्यक है।
CannotInstallToNetworkDrive=सेटअप नेटवर्क ड्राइव पर इंस्टॉल नहीं कर सकता।
CannotInstallToUNCPath=सेटअप UNC पथ पर इंस्टॉल नहीं कर सकता।
InvalidPath=आपको ड्राइव अक्षर के साथ पूरा पथ दर्ज करना होगा; उदाहरण के लिए:%n%nC:\App%n%nया इस रूप में UNC पथ:%n%n\\server\share
InvalidDrive=आपकी चुनी हुई ड्राइव या UNC शेयर मौजूद नहीं है या उस तक पहुँचा नहीं जा सकता। कृपया कोई दूसरा चुनें।
DiskSpaceWarningTitle=पर्याप्त डिस्क स्थान नहीं है
DiskSpaceWarning=इंस्टॉल करने के लिए सेटअप को कम से कम %1 KB खाली स्थान चाहिए, लेकिन चुनी गई ड्राइव में केवल %2 KB उपलब्ध है।%n%nक्या आप फिर भी जारी रखना चाहते हैं?
DirNameTooLong=फ़ोल्डर का नाम या पथ बहुत लंबा है।
InvalidDirName=फ़ोल्डर का नाम मान्य नहीं है।
BadDirName32=फ़ोल्डर के नाम में इनमें से कोई भी वर्ण नहीं हो सकता:%n%n%1
DirExistsTitle=फ़ोल्डर मौजूद है
DirExists=फ़ोल्डर:%n%n%1%n%nपहले से मौजूद है। क्या आप फिर भी उस फ़ोल्डर में इंस्टॉल करना चाहते हैं?
DirDoesntExistTitle=फ़ोल्डर मौजूद नहीं है
DirDoesntExist=फ़ोल्डर:%n%n%1%n%nमौजूद नहीं है। क्या आप यह फ़ोल्डर बनाना चाहते हैं?

; *** "Select Components" wizard page
WizardSelectComponents=घटक चुनें
SelectComponentsDesc=कौन से घटक इंस्टॉल किए जाने चाहिए?
SelectComponentsLabel2=वे घटक चुनें जिन्हें आप इंस्टॉल करना चाहते हैं; जिन्हें इंस्टॉल नहीं करना चाहते उनका चयन हटा दें। जब आप जारी रखने के लिए तैयार हों, तो आगे पर क्लिक करें।
; don't translate 'Full' as 'Normal' or 'Default'
FullInstallation=पूर्ण इंस्टॉलेशन
; don't translate 'Compact' as 'Minimal' or 'Default'
CompactInstallation=संक्षिप्त इंस्टॉलेशन
CustomInstallation=कस्टम इंस्टॉलेशन
NoUninstallWarningTitle=घटक मौजूद हैं
NoUninstallWarning=सेटअप को पता चला है कि निम्न घटक आपके कंप्यूटर पर पहले से इंस्टॉल हैं:%n%n%1%n%nइन घटकों का चयन हटाने से वे अनइंस्टॉल नहीं होंगे।%n%nक्या आप फिर भी जारी रखना चाहते हैं?
ComponentSize1=%1 KB
ComponentSize2=%1 MB
ComponentsDiskSpaceGBLabel=वर्तमान चयन के लिए कम से कम [gb] GB डिस्क स्थान आवश्यक है।
ComponentsDiskSpaceMBLabel=वर्तमान चयन के लिए कम से कम [mb] MB डिस्क स्थान आवश्यक है।

; *** "Select Additional Tasks" wizard page
WizardSelectTasks=अतिरिक्त कार्य चुनें
SelectTasksDesc=कौन से अतिरिक्त कार्य किए जाने चाहिए?
SelectTasksLabel2=वे अतिरिक्त कार्य चुनें जिन्हें आप चाहते हैं कि सेटअप [name] इंस्टॉल करते समय करे, फिर आगे पर क्लिक करें।

; *** "Select Start Menu Folder" wizard page
WizardSelectProgramGroup=प्रारंभ मेनू फ़ोल्डर चुनें
SelectStartMenuFolderDesc=सेटअप को प्रोग्राम के शॉर्टकट कहाँ रखने चाहिए?
SelectStartMenuFolderLabel3=सेटअप प्रोग्राम के शॉर्टकट निम्न प्रारंभ मेनू फ़ोल्डर में बनाएगा।
SelectStartMenuFolderBrowseLabel=जारी रखने के लिए आगे पर क्लिक करें। यदि आप कोई दूसरा फ़ोल्डर चुनना चाहते हैं, तो ब्राउज़ करें पर क्लिक करें।
MustEnterGroupName=आपको फ़ोल्डर का नाम दर्ज करना होगा।
GroupNameTooLong=फ़ोल्डर का नाम या पथ बहुत लंबा है।
InvalidGroupName=फ़ोल्डर का नाम मान्य नहीं है।
BadGroupName=फ़ोल्डर के नाम में इनमें से कोई भी वर्ण नहीं हो सकता:%n%n%1
NoProgramGroupCheck2=प्रारंभ मेनू फ़ोल्डर न बनाएँ(&D)

; *** "Ready to Install" wizard page
WizardReady=इंस्टॉल करने के लिए तैयार
ReadyLabel1=सेटअप अब आपके कंप्यूटर पर [name] इंस्टॉल करना शुरू करने के लिए तैयार है।
ReadyLabel2a=इंस्टॉलेशन जारी रखने के लिए इंस्टॉल करें पर क्लिक करें, या यदि आप कोई सेटिंग देखना या बदलना चाहते हैं तो पीछे पर क्लिक करें।
ReadyLabel2b=इंस्टॉलेशन जारी रखने के लिए इंस्टॉल करें पर क्लिक करें।
ReadyMemoUserInfo=उपयोगकर्ता जानकारी:
ReadyMemoDir=गंतव्य स्थान:
ReadyMemoType=सेटअप प्रकार:
ReadyMemoComponents=चुने गए घटक:
ReadyMemoGroup=प्रारंभ मेनू फ़ोल्डर:
ReadyMemoTasks=अतिरिक्त कार्य:

; *** TDownloadWizardPage wizard page and DownloadTemporaryFile
DownloadingLabel2=फ़ाइलें डाउनलोड हो रही हैं...
ButtonStopDownload=डाउनलोड रोकें(&S)
StopDownload=क्या आप वाकई डाउनलोड रोकना चाहते हैं?
ErrorDownloadAborted=डाउनलोड रोक दिया गया
ErrorDownloadFailed=डाउनलोड विफल रहा: %1 %2
ErrorDownloadSizeFailed=आकार प्राप्त करना विफल रहा: %1 %2
ErrorProgress=अमान्य प्रगति: %2 में से %1
ErrorFileSize=अमान्य फ़ाइल आकार: अपेक्षित %1, मिला %2

; *** TExtractionWizardPage wizard page and ExtractArchive
ExtractingLabel=फ़ाइलें निकाली जा रही हैं...
ButtonStopExtraction=निकालना रोकें(&S)
StopExtraction=क्या आप वाकई फ़ाइलें निकालना रोकना चाहते हैं?
ErrorExtractionAborted=निकालना रोक दिया गया
ErrorExtractionFailed=निकालना विफल रहा: %1

; *** Archive extraction failure details
ArchiveIncorrectPassword=पासवर्ड सही नहीं है
ArchiveIsCorrupted=संग्रह दूषित है
ArchiveUnsupportedFormat=संग्रह का प्रारूप समर्थित नहीं है

; *** "Preparing to Install" wizard page
WizardPreparing=इंस्टॉल करने की तैयारी
PreparingDesc=सेटअप आपके कंप्यूटर पर [name] इंस्टॉल करने की तैयारी कर रहा है।
PreviousInstallNotCompleted=पिछले प्रोग्राम का इंस्टॉलेशन/निष्कासन पूरा नहीं हुआ था। उस इंस्टॉलेशन को पूरा करने के लिए आपको अपना कंप्यूटर पुनरारंभ करना होगा।%n%nकंप्यूटर पुनरारंभ करने के बाद, [name] का इंस्टॉलेशन पूरा करने के लिए सेटअप फिर से चलाएँ।
CannotContinue=सेटअप जारी नहीं रह सकता। बाहर निकलने के लिए कृपया रद्द करें पर क्लिक करें।
ApplicationsFound=निम्न एप्लिकेशन उन फ़ाइलों का उपयोग कर रहे हैं जिन्हें सेटअप को अपडेट करना है। अनुशंसा की जाती है कि आप सेटअप को ये एप्लिकेशन स्वचालित रूप से बंद करने दें।
ApplicationsFound2=निम्न एप्लिकेशन उन फ़ाइलों का उपयोग कर रहे हैं जिन्हें सेटअप को अपडेट करना है। अनुशंसा की जाती है कि आप सेटअप को ये एप्लिकेशन स्वचालित रूप से बंद करने दें। इंस्टॉलेशन पूरा होने के बाद, सेटअप इन एप्लिकेशन को पुनरारंभ करने का प्रयास करेगा।
CloseApplications=एप्लिकेशन स्वचालित रूप से बंद करें(&A)
DontCloseApplications=एप्लिकेशन बंद न करें(&D)
ErrorCloseApplications=सेटअप सभी एप्लिकेशन स्वचालित रूप से बंद नहीं कर सका। अनुशंसा की जाती है कि जारी रखने से पहले आप वे सभी एप्लिकेशन बंद कर दें जो सेटअप द्वारा अपडेट की जाने वाली फ़ाइलों का उपयोग कर रहे हैं।
PrepareToInstallNeedsRestart=सेटअप को आपका कंप्यूटर पुनरारंभ करना होगा। कंप्यूटर पुनरारंभ करने के बाद, [name] का इंस्टॉलेशन पूरा करने के लिए सेटअप फिर से चलाएँ।%n%nक्या आप अभी पुनरारंभ करना चाहते हैं?

; *** "Installing" wizard page
WizardInstalling=इंस्टॉल हो रहा है
InstallingLabel=कृपया प्रतीक्षा करें, सेटअप आपके कंप्यूटर पर [name] इंस्टॉल कर रहा है।

; *** "Setup Completed" wizard page
FinishedHeadingLabel=[name] सेटअप विज़ार्ड पूरा हो रहा है
FinishedLabelNoIcons=सेटअप ने आपके कंप्यूटर पर [name] इंस्टॉल कर दिया है।
FinishedLabel=सेटअप ने आपके कंप्यूटर पर [name] इंस्टॉल कर दिया है। इंस्टॉल किए गए शॉर्टकट चुनकर एप्लिकेशन लॉन्च किया जा सकता है।
ClickFinish=सेटअप से बाहर निकलने के लिए समाप्त करें पर क्लिक करें।
FinishedRestartLabel=[name] का इंस्टॉलेशन पूरा करने के लिए, सेटअप को आपका कंप्यूटर पुनरारंभ करना होगा। क्या आप अभी पुनरारंभ करना चाहते हैं?
FinishedRestartMessage=[name] का इंस्टॉलेशन पूरा करने के लिए, सेटअप को आपका कंप्यूटर पुनरारंभ करना होगा।%n%nक्या आप अभी पुनरारंभ करना चाहते हैं?
ShowReadmeCheck=हाँ, मैं README फ़ाइल देखना चाहता/चाहती हूँ
YesRadio=हाँ, कंप्यूटर अभी पुनरारंभ करें(&Y)
NoRadio=नहीं, मैं कंप्यूटर बाद में पुनरारंभ करूँगा/करूँगी(&N)
; used for example as 'Run MyProg.exe'
RunEntryExec=%1 चलाएँ
; used for example as 'View Readme.txt'
RunEntryShellExec=%1 देखें

; *** "Setup Needs the Next Disk" stuff
ChangeDiskTitle=सेटअप को अगली डिस्क चाहिए
SelectDiskLabel2=कृपया डिस्क %1 डालें और ठीक पर क्लिक करें।%n%nयदि इस डिस्क की फ़ाइलें नीचे दिखाए गए फ़ोल्डर के अलावा किसी और फ़ोल्डर में हैं, तो सही पथ दर्ज करें या ब्राउज़ करें पर क्लिक करें।
PathLabel=पथ(&P):
FileNotInDir2=फ़ाइल "%1" "%2" में नहीं मिली। कृपया सही डिस्क डालें या कोई दूसरा फ़ोल्डर चुनें।
SelectDirectoryLabel=कृपया अगली डिस्क का स्थान बताएँ।

; *** Installation phase messages
SetupAborted=सेटअप पूरा नहीं हुआ।%n%nकृपया समस्या ठीक करें और सेटअप फिर से चलाएँ।
AbortRetryIgnoreSelectAction=कार्रवाई चुनें
AbortRetryIgnoreRetry=फिर से प्रयास करें(&T)
AbortRetryIgnoreIgnore=त्रुटि को अनदेखा करें और जारी रखें(&I)
AbortRetryIgnoreCancel=इंस्टॉलेशन रद्द करें
RetryCancelSelectAction=कार्रवाई चुनें
RetryCancelRetry=फिर से प्रयास करें(&T)
RetryCancelCancel=रद्द करें

; *** Installation status messages
StatusClosingApplications=एप्लिकेशन बंद किए जा रहे हैं...
StatusCreateDirs=निर्देशिकाएँ बनाई जा रही हैं...
StatusExtractFiles=फ़ाइलें निकाली जा रही हैं...
StatusDownloadFiles=फ़ाइलें डाउनलोड हो रही हैं...
StatusCreateIcons=शॉर्टकट बनाए जा रहे हैं...
StatusCreateIniEntries=INI प्रविष्टियाँ बनाई जा रही हैं...
StatusCreateRegistryEntries=रजिस्ट्री प्रविष्टियाँ बनाई जा रही हैं...
StatusRegisterFiles=फ़ाइलें पंजीकृत की जा रही हैं...
StatusSavingUninstall=अनइंस्टॉल की जानकारी सहेजी जा रही है...
StatusRunProgram=इंस्टॉलेशन समाप्त हो रहा है...
StatusRestartingApplications=एप्लिकेशन पुनरारंभ किए जा रहे हैं...
StatusRollback=परिवर्तन वापस लिए जा रहे हैं...

; *** Misc. errors
ErrorInternal2=आंतरिक त्रुटि: %1
ErrorFunctionFailedNoCode=%1 विफल रहा
ErrorFunctionFailed=%1 विफल रहा; कोड %2
ErrorFunctionFailedWithMessage=%1 विफल रहा; कोड %2.%n%3
ErrorExecutingProgram=फ़ाइल नहीं चलाई जा सकी:%n%1

; *** Registry errors
ErrorRegOpenKey=रजिस्ट्री कुंजी खोलने में त्रुटि:%n%1\%2
ErrorRegCreateKey=रजिस्ट्री कुंजी बनाने में त्रुटि:%n%1\%2
ErrorRegWriteKey=रजिस्ट्री कुंजी में लिखने में त्रुटि:%n%1\%2

; *** INI errors
ErrorIniEntry=फ़ाइल "%1" में INI प्रविष्टि बनाने में त्रुटि।

; *** File copying errors
FileAbortRetryIgnoreSkipNotRecommended=इस फ़ाइल को छोड़ें (अनुशंसित नहीं)(&S)
FileAbortRetryIgnoreIgnoreNotRecommended=त्रुटि को अनदेखा करें और जारी रखें (अनुशंसित नहीं)(&I)
SourceIsCorrupted=स्रोत फ़ाइल दूषित है
SourceDoesntExist=स्रोत फ़ाइल "%1" मौजूद नहीं है
SourceVerificationFailed=स्रोत फ़ाइल का सत्यापन विफल रहा: %1
VerificationSignatureDoesntExist=हस्ताक्षर फ़ाइल "%1" मौजूद नहीं है
VerificationSignatureInvalid=हस्ताक्षर फ़ाइल "%1" अमान्य है
VerificationKeyNotFound=हस्ताक्षर फ़ाइल "%1" एक अज्ञात कुंजी का उपयोग करती है
VerificationFileNameIncorrect=फ़ाइल का नाम सही नहीं है
VerificationFileTagIncorrect=फ़ाइल का टैग सही नहीं है
VerificationFileSizeIncorrect=फ़ाइल का आकार सही नहीं है
VerificationFileHashIncorrect=फ़ाइल का हैश सही नहीं है
ExistingFileReadOnly2=मौजूदा फ़ाइल को बदला नहीं जा सका क्योंकि वह केवल पढ़ने के लिए चिह्नित है।
ExistingFileReadOnlyRetry=केवल पढ़ने की विशेषता हटाएँ और फिर से प्रयास करें(&R)
ExistingFileReadOnlyKeepExisting=मौजूदा फ़ाइल रखें(&K)
ErrorReadingExistingDest=मौजूदा फ़ाइल को पढ़ने का प्रयास करते समय एक त्रुटि हुई:
FileExistsSelectAction=कार्रवाई चुनें
FileExists2=फ़ाइल पहले से मौजूद है।
FileExistsOverwriteExisting=मौजूदा फ़ाइल को अधिलेखित करें(&O)
FileExistsKeepExisting=मौजूदा फ़ाइल रखें(&K)
FileExistsOverwriteOrKeepAll=अगले टकरावों के लिए भी यही करें(&D)
ExistingFileNewerSelectAction=कार्रवाई चुनें
ExistingFileNewer2=मौजूदा फ़ाइल उस फ़ाइल से नई है जिसे सेटअप इंस्टॉल करने का प्रयास कर रहा है।
ExistingFileNewerOverwriteExisting=मौजूदा फ़ाइल को अधिलेखित करें(&O)
ExistingFileNewerKeepExisting=मौजूदा फ़ाइल रखें (अनुशंसित)(&K)
ExistingFileNewerOverwriteOrKeepAll=अगले टकरावों के लिए भी यही करें(&D)
ErrorChangingAttr=मौजूदा फ़ाइल की विशेषताएँ बदलने का प्रयास करते समय एक त्रुटि हुई:
ErrorCreatingTemp=गंतव्य निर्देशिका में फ़ाइल बनाने का प्रयास करते समय एक त्रुटि हुई:
ErrorReadingSource=स्रोत फ़ाइल को पढ़ने का प्रयास करते समय एक त्रुटि हुई:
ErrorCopying=फ़ाइल की प्रतिलिपि बनाने का प्रयास करते समय एक त्रुटि हुई:
ErrorDownloading=फ़ाइल डाउनलोड करने का प्रयास करते समय एक त्रुटि हुई:
ErrorExtracting=संग्रह निकालने का प्रयास करते समय एक त्रुटि हुई:
ErrorReplacingExistingFile=मौजूदा फ़ाइल को बदलने का प्रयास करते समय एक त्रुटि हुई:
; 'RestartReplace' is an internal name, you may keep it as is
ErrorRestartReplace=RestartReplace विफल रहा:
ErrorRenamingTemp=गंतव्य निर्देशिका में फ़ाइल का नाम बदलने का प्रयास करते समय एक त्रुटि हुई:
ErrorRegisterServer=DLL/OCX को पंजीकृत नहीं किया जा सका: %1
ErrorRegSvr32Failed=RegSvr32 निकास कोड %1 के साथ विफल रहा
ErrorRegisterTypeLib=टाइप लाइब्रेरी को पंजीकृत नहीं किया जा सका: %1

; *** Uninstall display name markings
; used for example as 'My Program (32-bit)'
UninstallDisplayNameMark=%1 (%2)
; used for example as 'My Program (32-bit, All users)'
UninstallDisplayNameMarks=%1 (%2, %3)
UninstallDisplayNameMark32Bit=32-बिट
UninstallDisplayNameMark64Bit=64-बिट
UninstallDisplayNameMarkAllUsers=सभी उपयोगकर्ता
UninstallDisplayNameMarkCurrentUser=वर्तमान उपयोगकर्ता

; *** Post-installation errors
ErrorOpeningReadme=README फ़ाइल को खोलने का प्रयास करते समय एक त्रुटि हुई।
ErrorRestartingComputer=सेटअप कंप्यूटर को पुनरारंभ नहीं कर सका। कृपया इसे स्वयं करें।

; *** Uninstaller messages
UninstallNotFound=फ़ाइल "%1" मौजूद नहीं है। अनइंस्टॉल नहीं किया जा सकता।
UninstallOpenError=फ़ाइल "%1" नहीं खोली जा सकी। अनइंस्टॉल नहीं किया जा सकता
UninstallUnsupportedVer=अनइंस्टॉल लॉग फ़ाइल "%1" ऐसे प्रारूप में है जिसे अनइंस्टॉलर का यह संस्करण नहीं पहचानता। अनइंस्टॉल नहीं किया जा सकता
UninstallUnknownEntry=अनइंस्टॉल लॉग में एक अज्ञात प्रविष्टि (%1) मिली
ConfirmUninstall=क्या आप वाकई %1 और उसके सभी घटकों को पूरी तरह हटाना चाहते हैं?
UninstallOnlyOnWin64=यह इंस्टॉलेशन केवल 64-बिट Windows पर अनइंस्टॉल किया जा सकता है।
OnlyAdminCanUninstall=यह इंस्टॉलेशन केवल व्यवस्थापकीय अधिकारों वाला उपयोगकर्ता ही अनइंस्टॉल कर सकता है।
UninstallStatusLabel=कृपया प्रतीक्षा करें, %1 को आपके कंप्यूटर से हटाया जा रहा है।
UninstalledAll=%1 को आपके कंप्यूटर से सफलतापूर्वक हटा दिया गया।
UninstalledMost=%1 का अनइंस्टॉल पूरा हुआ।%n%nकुछ तत्व हटाए नहीं जा सके। इन्हें स्वयं हटाया जा सकता है।
UninstalledAndNeedsRestart=%1 का अनइंस्टॉलेशन पूरा करने के लिए, आपके कंप्यूटर को पुनरारंभ करना होगा।%n%nक्या आप अभी पुनरारंभ करना चाहते हैं?
UninstallDataCorrupted="%1" फ़ाइल दूषित है। अनइंस्टॉल नहीं किया जा सकता

; *** Uninstallation phase messages
ConfirmDeleteSharedFileTitle=साझा फ़ाइल हटाएँ?
ConfirmDeleteSharedFile2=सिस्टम के अनुसार निम्न साझा फ़ाइल का उपयोग अब कोई प्रोग्राम नहीं कर रहा है। क्या आप चाहते हैं कि अनइंस्टॉल इस साझा फ़ाइल को हटा दे?%n%nयदि कोई प्रोग्राम अब भी इस फ़ाइल का उपयोग कर रहा है और इसे हटा दिया जाता है, तो हो सकता है कि वे प्रोग्राम ठीक से काम न करें। यदि आप निश्चित नहीं हैं, तो नहीं चुनें। फ़ाइल को अपने सिस्टम पर रहने देने से कोई नुकसान नहीं होगा।
SharedFileNameLabel=फ़ाइल का नाम:
SharedFileLocationLabel=स्थान:
WizardUninstalling=अनइंस्टॉल की स्थिति
StatusUninstalling=%1 अनइंस्टॉल हो रहा है...

; *** Shutdown block reasons
ShutdownBlockReasonInstallingApp=%1 इंस्टॉल हो रहा है।
ShutdownBlockReasonUninstallingApp=%1 अनइंस्टॉल हो रहा है।

; The custom messages below aren't used by Setup itself, but if you make
; use of them in your scripts, you'll want to translate them.

[CustomMessages]

NameAndVersion=%1 संस्करण %2
AdditionalIcons=अतिरिक्त शॉर्टकट:
CreateDesktopIcon=डेस्कटॉप शॉर्टकट बनाएँ(&D)
CreateQuickLaunchIcon=Quick Launch शॉर्टकट बनाएँ(&Q)
ProgramOnTheWeb=वेब पर %1
UninstallProgram=%1 अनइंस्टॉल करें
LaunchProgram=%1 लॉन्च करें
AssocFileExtension=%1 को %2 फ़ाइल एक्सटेंशन के साथ संबद्ध करें(&A)
AssocingFileExtension=%1 को %2 फ़ाइल एक्सटेंशन के साथ संबद्ध किया जा रहा है...
AutoStartProgramGroupDescription=स्टार्टअप:
AutoStartProgram=%1 को स्वचालित रूप से शुरू करें
AddonHostProgramNotFound=आपके चुने हुए फ़ोल्डर में %1 नहीं मिला।%n%nक्या आप फिर भी जारी रखना चाहते हैं?
